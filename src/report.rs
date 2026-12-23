//! The result of a run: judged from the raw data, printed, or saved as JSON.

use std::{
    collections::BTreeMap,
    fmt::{self, Display, Formatter},
    fs,
    path::Path,
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::{
    Outcome,
    assets::digest_text,
    observation::{self as layout, Observations, Plan},
    sensor,
    verdict::{Judgement, Rate, Verdict, judge},
};

/// Grows when a program that reads the JSON would have to change.
pub const SCHEMA: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    pub sensor: String,
    pub release: String,
    /// SHA-256 of the files of the sensor, of the VM image and of the actions.
    pub files: String,
    pub image: String,
    pub scenarios: String,
    pub kernel: String,
    pub rounds: usize,
    /// The last known alarms are in the log. Without them, silence cannot be trusted.
    pub trusted: bool,
    pub cases: Vec<CaseReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaseReport {
    pub action: String,
    pub goal: String,
    pub command: String,
    #[serde(flatten)]
    pub judgement: Judgement,
}

/// Reads the folder of a run, or a report saved as JSON.
pub fn load(path: &Path) -> Result<Report> {
    if path.is_dir() { judge_run(path) } else { read_json(path) }
        .with_context(|| format!("cannot load {}", path.display()))
}

fn read_json(path: &Path) -> Result<Report> {
    #[derive(Deserialize)]
    struct Versioned {
        schema: u32,
    }
    let text = fs::read(path)?;
    let Versioned { schema } = serde_json::from_slice(&text)?;
    ensure!(schema == SCHEMA, "the report has schema {schema}, this version reads {SCHEMA}");
    Ok(serde_json::from_slice(&text)?)
}

fn judge_run(run: &Path) -> Result<Report> {
    let read = |path: &Path| fs::read(path).with_context(|| format!("cannot read {}", path.display()));
    let results = run.join(layout::RESULTS_DIR);
    let plan: Plan = serde_json::from_slice(&read(&run.join(layout::PLAN))?)?;
    let seen: Observations = serde_json::from_slice(&read(&results.join(layout::OBSERVATIONS))?)?;
    let sensor = sensor::by_name(&plan.sensor)?;
    let log = sensor::parse_log(sensor, &String::from_utf8_lossy(&read(&results.join(layout::SENSOR_LOG))?));

    let mut cases = Vec::new();
    for action in &plan.actions {
        for (index, case) in action.cases.iter().enumerate() {
            let rounds: Vec<_> =
                seen.executions.iter().filter(|e| e.action == action.id && e.case == index).collect();
            let expected = action
                .expected(case, &plan.sensor)
                .with_context(|| format!("action `{}` has a case without expectation", action.id))?;
            cases.push(CaseReport {
                action: action.id.clone(),
                goal: action.goal.clone(),
                command: case.argv.join(" "),
                judgement: judge(&rounds, &log, expected),
            });
        }
    }
    Ok(Report {
        schema: SCHEMA,
        trusted: seen.final_canary.is_some_and(|pid| sensor.canary().heard(pid, &log.alerts)),
        scenarios: digest_text(&serde_json::to_vec(&plan.actions)?),
        sensor: plan.sensor,
        release: plan.release,
        files: plan.files,
        image: plan.image,
        kernel: seen.kernel,
        rounds: plan.rounds as usize,
        cases,
    })
}

impl Report {
    /// Missing alarms are findings, not failures: only a comparison can tell a regression.
    pub fn outcome(&self) -> Outcome {
        let invalid = |case: &CaseReport| matches!(case.judgement.verdict, Verdict::Invalid(_));
        if self.trusted && !self.cases.iter().any(invalid) { Outcome::Success } else { Outcome::Inconclusive }
    }

    pub fn summary(&self) -> String {
        let mut totals = BTreeMap::new();
        for case in &self.cases {
            *totals.entry(label(&case.judgement.verdict)).or_insert(0) += 1;
        }
        let totals: Vec<_> = totals.iter().map(|(label, count)| format!("{count} {label}")).collect();
        let Self { sensor, release, kernel, rounds, .. } = self;
        format!("{sensor} {release} on Linux {kernel}, {rounds} rounds: {}", totals.join(", "))
    }
}

impl Display for Report {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        for group in self.cases.chunk_by(|a, b| a.action == b.action) {
            writeln!(f, "{}", group[0].goal)?;
            let width = group.iter().map(|case| case.command.len()).max().unwrap_or(0);
            for CaseReport { command, judgement, .. } in group {
                writeln!(f, "  {command:<width$}  {}", describe(judgement))?;
                if !matches!(judgement.verdict, Verdict::Detected | Verdict::Quiet) {
                    for line in seen(judgement) {
                        writeln!(f, "    {line}")?;
                    }
                }
            }
            writeln!(f)?;
        }
        writeln!(f, "{}", self.summary())?;
        if !self.trusted {
            writeln!(f, "WARNING: the last known alarms are missing, silent cases cannot be trusted.")?;
        }
        writeln!(f, "These cases are a sample: the totals do not measure the coverage of the sensor.")?;
        Ok(())
    }
}

/// What the sensor saw tells a rule that does not match from an event that never arrived.
fn seen(judgement: &Judgement) -> Vec<String> {
    if judgement.seen.is_empty() {
        return vec!["the sensor saw nothing about this process".into()];
    }
    judgement.seen.iter().map(|(field, values)| format!("{field} = {}", show(Some(values)))).collect()
}

/// The values of a field, with a count only for those that change from round to round.
pub fn show(values: Option<&BTreeMap<String, Rate>>) -> String {
    let values = values.into_iter().flatten();
    let values: Vec<_> = values
        .map(|(value, rate)| if rate.always() { value.clone() } else { format!("{value} ({rate})") })
        .collect();
    if values.is_empty() { "nothing".into() } else { values.join(" or ") }
}

impl Display for Rate {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.times, self.rounds)
    }
}

fn label(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Detected => "ok",
        Verdict::Flaky => "FLAKY",
        Verdict::OtherAlarm => "OTHER",
        Verdict::Silent => "SILENT",
        Verdict::Quiet => "quiet",
        Verdict::Noisy => "NOISE",
        Verdict::Invalid(_) => "invalid",
    }
}

fn describe(judgement: &Judgement) -> String {
    let mut text = label(&judgement.verdict).to_owned();
    match &judgement.verdict {
        Verdict::Flaky => text += &format!(" {}", judgement.expected),
        Verdict::Invalid(reason) => text += &format!(" ({reason})"),
        _ => {}
    }
    if !judgement.others.is_empty() {
        let others: Vec<_> = judgement
            .others
            .iter()
            .map(|(rule, rate)| if rate.always() { rule.clone() } else { format!("{rule} {rate}") })
            .collect();
        let title = if judgement.verdict == Verdict::Noisy { "alarms" } else { "other alarms" };
        text += &format!(" [{title}: {}]", others.join(", "));
    }
    text
}
