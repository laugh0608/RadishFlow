//! The original artwork, display tags and scalar version comparison are
//! meaningful only for the built-in example. No tags participate in joins.
use super::{GraphView, PortDirection, PortKind};

impl GraphView {
    pub(in crate::pr76_workbench) fn is_sample(&self) -> bool {
        use PortDirection::{Inlet, Outlet};
        if self.document_id != "doc-pr76-acyclic"
            || self.units.len() != 4
            || self.streams.len() != 5
        {
            return false;
        }
        let matches = |id: &str, kind: &str, expected: &[(&str, PortDirection, &str)]| {
            self.units.iter().any(|u| {
                u.id == id
                    && u.kind == kind
                    && u.ports.len() == expected.len()
                    && expected.iter().all(|&(name, direction, stream)| {
                        self.streams.iter().any(|s| s.id == stream)
                            && u.ports.iter().any(|p| {
                                p.kind == PortKind::Material
                                    && p.direction == direction
                                    && p.name == name
                                    && p.stream_id.as_deref() == Some(stream)
                            })
                    })
            })
        };
        matches("u-feed", "feed", &[("outlet", Outlet, "s-feed")])
            && matches(
                "u-heater",
                "heater",
                &[("inlet", Inlet, "s-feed"), ("outlet", Outlet, "s-heated")],
            )
            && matches(
                "u-valve",
                "valve",
                &[
                    ("inlet", Inlet, "s-heated"),
                    ("outlet", Outlet, "s-throttled"),
                ],
            )
            && matches(
                "u-flash",
                "flash_drum",
                &[
                    ("inlet", Inlet, "s-throttled"),
                    ("vapor", Outlet, "s-vap"),
                    ("liquid", Outlet, "s-liq"),
                ],
            )
    }
}
