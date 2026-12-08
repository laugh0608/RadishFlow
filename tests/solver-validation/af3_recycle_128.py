"""Generate the 128-block fixed-T/P project used for the AF3 macOS receipt baseline."""

import json
from copy import deepcopy
from pathlib import Path


def build_project(sample_path: Path) -> dict:
    project = json.loads(sample_path.read_text(encoding="utf-8"))
    document = project["document"]
    title = "AF3 128 fixed T/P recycle blocks"
    document["metadata"].update(documentId="af3-recycle-128", title=title)
    flow = document["flowsheet"]
    flow["name"] = title
    streams = {
        name: flow["streams"][name]
        for name in ("s-fresh", "s-circulation", "s-recycle", "s-bleed")
    }
    units = {
        name: flow["units"][name] for name in ("feed-1", "mixer-2", "splitter-1")
    }
    units["feed-1"]["ports"][0]["stream_id"] = "s-fresh"
    streams["s-fresh"]["total_molar_flow_mol_s"] = 2.0
    streams["s-fresh"]["overall_mole_fractions"] = {"ethane": 0.5, "methane": 0.5}
    units["splitter-1"]["parameters"]["outlet_a_split_fraction"] = 0.5
    flow["streams"] = {}
    flow["units"] = {}
    plan = project["simulation"]["steadyStatePlan"]
    tear_template = plan["tears"][0]
    plan["tears"] = []

    for block in range(1, 129):
        prefix = f"b{block:04}-"
        for name, source in streams.items():
            stream = deepcopy(source)
            stream["id"] = stream["name"] = prefix + name
            flow["streams"][stream["id"]] = stream
        for name, source in units.items():
            unit = deepcopy(source)
            unit["id"] = unit["name"] = prefix + name
            for port in unit["ports"]:
                port["stream_id"] = prefix + port["stream_id"]
            flow["units"][unit["id"]] = unit
        tear = deepcopy(tear_template)
        tear["streamId"] = prefix + tear["streamId"]
        for endpoint in ("source", "sink"):
            tear[endpoint]["unitId"] = prefix + tear[endpoint]["unitId"]
        # Alternate starts on opposite sides of the 1 mol/s recycle solution.
        if block % 2 == 0:
            tear["initialization"] = {
                "kind": "component_flows",
                "valuesMolS": [
                    {"componentId": component, "value": 2.0}
                    for component in ("ethane", "methane")
                ],
            }
        plan["tears"].append(tear)
    return project


if __name__ == "__main__":
    sample = (
        Path(__file__).resolve().parents[2]
        / "examples/flowsheets/fixed-tp-recycle-binary-hydrocarbon.rfproj.json"
    )
    print(json.dumps(build_project(sample), indent=2))
