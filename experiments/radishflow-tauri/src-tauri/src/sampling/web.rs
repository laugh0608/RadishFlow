//! Only whitelisted metadata from the current page may reach the trace file.
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};
use std::{fmt, marker::PhantomData};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_ROWS: usize = 4096;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

const EVENTS: &[&str] = &[
    "input",
    "queued",
    "superseded",
    "invoke",
    "invoke_ok",
    "invoke_error",
    "arrival",
    "adopted",
    "ignored",
    "recovery",
    "rejected",
    "disconnected",
    "commit_readings",
    "commit_placeholders",
    "commit_unobserved",
];
const ACTIONS: &[&str] = &[
    "attach_workbench",
    "get_snapshot",
    "list_cases",
    "create_case",
    "create_blank_case",
    "open_case",
    "preview_fork",
    "fork_case",
    "preview_export",
    "choose_export",
    "confirm_export",
    "inspect_delivery",
    "inspect_import",
    "prepare_import",
    "confirm_import",
    "dismiss_delivery",
    "close_case",
    "open_sample_copy",
    "open_saved_copy",
    "select_package",
    "confirm_package",
    "confirm_components",
    "discard_package",
    "update_draft",
    "edit_feed",
    "edit_equipment",
    "paste_feed",
    "switch_unit",
    "apply_draft",
    "discard_draft",
    "place_unit",
    "move_unit",
    "set_viewport",
    "preview_topology",
    "confirm_topology",
    "confirm_feed_review",
    "resolve_upgrade",
    "cancel_topology",
    "undo",
    "redo",
    "pause_auto",
    "resume_auto",
    "cancel_run",
    "compare_model_versions",
    "freeze_model_version",
    "continue_model_version",
    "save_version",
    "continue_version",
    "save_copy",
    "resolve_close",
    "heater_design",
    "vapor_design",
];
const PHASES: &[&str] = &[
    "idle",
    "opening",
    "picking",
    "checking",
    "confirming",
    "solving",
    "verifying",
    "draining",
    "saving",
    "closed",
];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WebTrace {
    pub page: String,
    #[serde(deserialize_with = "read_rows")]
    pub rows: Vec<WebRow>,
    pub dropped: u64,
    pub pending: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WebRow {
    pub us: u64,
    pub event: String,
    pub view: Option<String>,
    pub session: Option<String>,
    pub request: Option<String>,
    pub run: Option<String>,
    pub result: Option<String>,
    pub seq: Option<u64>,
    pub channel: Option<u64>,
    pub bytes: Option<u64>,
    pub input: Option<u64>,
    pub action: Option<String>,
    pub phase: Option<String>,
}

impl WebTrace {
    pub fn parse(raw: &str, page: u64) -> Option<Self> {
        if raw.len() > MAX_BYTES {
            return None;
        }
        // A deserializer error can contain page-supplied strings. Never log it.
        let Object(trace) = serde_json::from_str::<Object<Self>>(raw).ok()?;
        (trace.page == page.to_string()
            && trace.dropped <= MAX_SAFE_INTEGER
            && trace.pending <= MAX_SAFE_INTEGER)
            .then_some(trace)
    }
}

impl WebRow {
    fn valid(&self) -> bool {
        let ids = [
            &self.view,
            &self.session,
            &self.request,
            &self.run,
            &self.result,
        ];
        let counters = [
            Some(self.us),
            self.seq,
            self.channel,
            self.bytes,
            self.input,
        ];
        EVENTS.contains(&self.event.as_str())
            && self.action.as_deref().is_none_or(|a| ACTIONS.contains(&a))
            && self.phase.as_deref().is_none_or(|p| PHASES.contains(&p))
            && ids.into_iter().flatten().all(|id| {
                id.parse::<u64>()
                    .is_ok_and(|value| value.to_string() == *id)
            })
            && counters
                .into_iter()
                .flatten()
                .all(|n| n <= MAX_SAFE_INTEGER)
    }
}

// Serde also accepts positional arrays for structs. Require named fields at
// both levels and reject duplicate keys before anything can overwrite them.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Named<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Named<T> {
            type Value = Object<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named record")
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }
        de.deserialize_map(Named(PhantomData))
    }
}

fn read_rows<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<WebRow>, D::Error> {
    struct Rows;
    impl<'de> Visitor<'de> for Rows {
        type Value = Vec<WebRow>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("bounded web trace")
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let mut rows = Vec::new();
            let mut previous = 0;
            while let Some(Object(row)) = seq.next_element::<Object<WebRow>>()? {
                if rows.len() == MAX_ROWS || row.us < previous || !row.valid() {
                    return Err(S::Error::custom("invalid web trace"));
                }
                previous = row.us;
                rows.push(row);
            }
            Ok(rows)
        }
    }
    de.deserialize_seq(Rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn payload(rows: &str) -> String {
        format!(r#"{{"page":"7","rows":[{rows}],"dropped":1,"pending":2}}"#)
    }

    #[test]
    fn preserves_ties_opaque_ids_and_incomplete_counters() {
        let raw = payload(
            r#"{"us":1,"event":"invoke","view":"18446744073709551615",
            "session":"3","request":"6","run":null,"input":1,"bytes":166,
            "channel":0,"action":"apply_draft"},
            {"us":1,"event":"arrival","seq":12,"phase":"solving","run":"20"}"#,
        );
        let trace = WebTrace::parse(&raw, 7).unwrap();
        assert_eq!((trace.dropped, trace.pending), (1, 2));
        assert_eq!(trace.rows[0].view.as_deref(), Some("18446744073709551615"));
        assert_eq!(trace.rows[1].run.as_deref(), Some("20"));
        assert!(WebTrace::parse(&raw, 8).is_none());
    }

    #[test]
    fn rejects_whole_payload_on_bad_shape_time_or_unsafe_metadata() {
        for row in [
            r#"{"us":1,"event":"input","text":"untrusted"}"#,
            r#"{"us":1,"event":"input","event":"input"}"#,
            r#"{"us":2,"event":"input"},{"us":1,"event":"queued"}"#,
            r#"{"us":-1,"event":"input"}"#,
            r#"{"us":1.5,"event":"input"}"#,
            r#"{"us":1,"event":"input","seq":9007199254740992}"#,
            r#"{"us":1,"event":"invoke","bytes":-1}"#,
            r#"{"us":1,"event":"input","run":"18446744073709551616"}"#,
            r#"{"us":1,"event":"input","request":"01"}"#,
            r#"{"us":1,"event":"input","result":"+1"}"#,
            r#"[1,"input",null,null,null,null,null,null,null,null,null,null,null]"#,
        ] {
            assert!(WebTrace::parse(&payload(row), 7).is_none());
        }
        for field in [
            "event", "view", "session", "request", "run", "result", "action", "phase",
        ] {
            let mut row = json!({"us":1, "event":"input"});
            row[field] = json!("/private/example");
            assert!(WebTrace::parse(&payload(&row.to_string()), 7).is_none());
        }
        assert!(WebTrace::parse(r#"["7",[],0,0]"#, 7).is_none());
        assert!(
            WebTrace::parse(r#"{"page":"7","rows":[],"pending":0,"dropped":0,"x":0}"#, 7).is_none()
        );
    }

    #[test]
    fn bounds_wire_size_and_events_separately() {
        let row = r#"{"us":0,"event":"commit_unobserved"}"#;
        let mut rows = vec![row; MAX_ROWS];
        let mut raw = payload(&rows.join(","));
        raw.push_str(&" ".repeat(MAX_BYTES - raw.len()));
        assert_eq!(WebTrace::parse(&raw, 7).unwrap().rows.len(), MAX_ROWS);
        raw.push(' ');
        assert!(WebTrace::parse(&raw, 7).is_none());
        rows.push(row);
        assert!(WebTrace::parse(&payload(&rows.join(",")), 7).is_none());
    }
}
