//! Quota observations over an already scoped, read-only SCM snapshot.
use super::{INVALID, checked_with};
use crate::reconcile::lifecycle::remaining;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

const HOUR: u64 = 3600;
const MAX_EVENTS: usize = 4096;
const CONCURRENT: &str = "prConcurrentLimit";
const HOURLY: &str = "prHourlyLimit";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    config: String,
    now: u64,
    open_prs: Option<usize>,
    created_prs: Option<Vec<u64>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    OpeningFits,
    LimitReached,
    MissingUsage,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    holds: BTreeSet<&'static str>,
    concurrent_limit: usize,
    hourly_limit: usize,
    open_prs: Option<usize>,
    created_this_hour: Option<usize>,
    remaining_prs: Option<usize>,
    outcome: Outcome,
}

fn root_limits(root: &Map<String, Value>) -> Option<(usize, usize)> {
    if !root.get("extends")?.as_array()?.iter().all(|item| {
        matches!(
            item.as_str(),
            Some("group:allNonMajor" | "group:definitelyTyped")
        )
    }) {
        return None;
    }
    if let Some(rules) = root.get("packageRules")
        && rules.as_array()?.iter().any(|rule| {
            rule.get("extends").is_some()
                || rule.get(CONCURRENT).is_some()
                || rule.get(HOURLY).is_some()
        })
    {
        return None;
    }
    let limit = |name, default| match root.get(name) {
        Some(value) => usize::try_from(u32::try_from(value.as_u64()?).ok()?).ok(),
        None => Some(default),
    };
    Some((limit(CONCURRENT, 10)?, limit(HOURLY, 2)?))
}

/// Root operating decisions only. No repository setting can authorize a
/// dashboard write, bypass an independently required approval or raise a limit.
pub(crate) struct RootLifecyclePolicy {
    pub(crate) concurrent: usize,
    pub(crate) hourly: usize,
    pub(crate) dashboard: bool,
    pub(crate) approval: bool,
}

pub(crate) fn lifecycle_policy(source: &str) -> Result<RootLifecyclePolicy, &'static str> {
    let (_, policy) = checked_with(source, |root| {
        if root.get("enabled").and_then(Value::as_bool) == Some(false) {
            return None;
        }
        let (concurrent, hourly) = root_limits(root)?;
        let dashboard = match root.get("dependencyDashboard") {
            None => true, // the pinned config:best-practices preset
            Some(Value::Bool(value)) => *value,
            Some(Value::Object(value)) if value.len() == 1 => value.get("enabled")?.as_bool()?,
            _ => return None,
        };
        // This field is accepted only by this restricted lifecycle
        // projection. Normal planning still rejects executable settings.
        let approval = match root.get("dependencyDashboardApproval") {
            None => false,
            Some(Value::Bool(value)) => *value,
            _ => return None,
        };
        if approval && !dashboard {
            return None;
        }
        Some(RootLifecyclePolicy {
            concurrent,
            hourly,
            dashboard,
            approval,
        })
    })
    .ok_or(INVALID)?;
    Ok(policy)
}

/// The pinned source counts creation timestamps strictly after the current
/// UTC hour boundary, including the trusted current instant. Duplicate
/// timestamps can represent distinct PRs; the scoped caller supplies events.
pub(crate) fn source_utc_hour_usage(now: u64, times: &[u64]) -> Result<(u64, usize), &'static str> {
    if times.len() > MAX_EVENTS || times.iter().any(|&time| time > now) {
        return Err(INVALID);
    }
    let hour_start = now / HOUR * HOUR;
    Ok((
        hour_start,
        times.iter().filter(|&&time| time > hour_start).count(),
    ))
}

/// Inspect the capacity for creating an ordinary PR under root limits.
/// The caller supplies complete, scoped observations for each positive limit.
pub fn inspect(source: &str) -> Result<Report, &'static str> {
    if source.len() > 1024 * 1024 {
        return Err(INVALID);
    }
    let request: Request = serde_json::from_str(source).map_err(|_| INVALID)?;
    if request.schema != 1 {
        return Err(INVALID);
    }
    let (review, (concurrent_limit, hourly_limit)) =
        checked_with(&request.config, root_limits).ok_or(INVALID)?;
    let created_this_hour = request
        .created_prs
        .as_deref()
        .map(|times| source_utc_hour_usage(request.now, times).map(|(_, count)| count))
        .transpose()?;
    let missing = (concurrent_limit > 0 && request.open_prs.is_none())
        || (hourly_limit > 0 && created_this_hour.is_none());
    let capacity = remaining(concurrent_limit, request.open_prs.unwrap_or(usize::MAX)).min(
        remaining(hourly_limit, created_this_hour.unwrap_or(usize::MAX)),
    );
    let remaining_prs =
        (!missing && (concurrent_limit > 0 || hourly_limit > 0)).then_some(capacity);
    let outcome = if missing {
        Outcome::MissingUsage
    } else if capacity == 0 {
        Outcome::LimitReached
    } else {
        Outcome::OpeningFits
    };
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        holds: review.report.holds,
        concurrent_limit,
        hourly_limit,
        open_prs: request.open_prs,
        created_this_hour,
        remaining_prs,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::{Outcome, Report, inspect};
    use serde_json::{Value, json};

    fn request(options: &str, open_prs: Value, created_prs: Value) -> Result<Report, &'static str> {
        inspect(
            &json!({
                "schema":1,
                "config":format!("{{extends:['config:best-practices'],{options}}}"),
                "now":5400,
                "open_prs":open_prs,
                "created_prs":created_prs,
            })
            .to_string(),
        )
    }

    #[test]
    fn utc_hour_excludes_earlier_and_boundary_events() -> Result<(), &'static str> {
        let room = request("", json!(9), json!([3599, 3600, 3601]))?;
        assert_eq!((room.concurrent_limit, room.hourly_limit), (10, 2));
        assert_eq!(room.created_this_hour, Some(1));
        assert_eq!(room.remaining_prs, Some(1));
        assert_eq!(room.outcome, Outcome::OpeningFits);
        let full = request("", json!(9), json!([3601, 5400]))?;
        assert_eq!(full.outcome, Outcome::LimitReached);
        assert_eq!(full.remaining_prs, Some(0));
        assert_eq!(
            request("", json!(10), json!([]))?.outcome,
            Outcome::LimitReached
        );
        Ok(())
    }

    #[test]
    fn zero_limits_need_no_usage_and_future_events_always_fail() -> Result<(), &'static str> {
        let unlimited = "prConcurrentLimit:0,prHourlyLimit:0";
        let free = request(unlimited, Value::Null, Value::Null)?;
        assert_eq!(free.outcome, Outcome::OpeningFits);
        assert_eq!(free.remaining_prs, None);
        assert!(request(unlimited, json!(4), json!([5401])).is_err());
        assert_eq!(
            request("", Value::Null, json!([]))?.outcome,
            Outcome::MissingUsage
        );
        assert_eq!(
            request("prConcurrentLimit:0", Value::Null, json!([3601]))?.remaining_prs,
            Some(1)
        );
        Ok(())
    }

    #[test]
    fn scopes_without_a_root_quota_projection_are_rejected() {
        for settings in [
            "prConcurrentLimit:null",
            "prHourlyLimit:-1",
            "prHourlyLimit:4294967296",
            "npm:{prHourlyLimit:0}",
            "packageRules:[{matchManagers:['npm'],prHourlyLimit:2}]",
            "packageRules:[{extends:['group:allNonMajor']}]",
            "branchConcurrentLimit:0",
            "postUpgradeTasks:{}",
        ] {
            assert!(
                request(settings, json!(0), json!([])).is_err(),
                "{settings}"
            );
        }
    }
}
