//! Endpoints always name real material ports. Only Rust allocates a new stream.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TopologyPort {
    pub unit_id: String,
    pub port: String,
}

// The order of an array must not decide which string is the unit ID.
impl<'de> Deserialize<'de> for TopologyPort {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Endpoint;
        impl<'de> serde::de::Visitor<'de> for Endpoint {
            type Value = TopologyPort;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a material port object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                map: A,
            ) -> Result<Self::Value, A::Error> {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase", deny_unknown_fields)]
                struct Fields {
                    unit_id: String,
                    port: String,
                }
                let Fields { unit_id, port } =
                    Fields::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                Ok(TopologyPort { unit_id, port })
            }
        }
        de.deserialize_map(Endpoint)
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TopologyEnd {
    Source,
    Sink,
    Both,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum TopologyEdit {
    Connect {
        source: TopologyPort,
        #[serde(deserialize_with = "Deserialize::deserialize")]
        sink: Option<TopologyPort>,
    },
    /// The complete intended binding, never a partial patch to unknown ends.
    Bind {
        stream_id: String,
        source: TopologyPort,
        #[serde(deserialize_with = "Deserialize::deserialize")]
        sink: Option<TopologyPort>,
    },
    Disconnect {
        stream_id: String,
        end: TopologyEnd,
    },
    DeleteStream {
        stream_id: String,
    },
    DeleteUnit {
        unit_id: String,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TopologyPreview {
    pub preview_id: String,
    pub edit: TopologyEdit,
    pub summary: String,
    pub impact: Vec<String>,
    pub stream_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TopologyView {
    pub edit_id: Option<String>,
    pub redo_id: Option<String>,
    pub preview: Option<TopologyPreview>,
}
