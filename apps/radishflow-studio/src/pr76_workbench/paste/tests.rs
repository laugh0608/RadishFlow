use super::*;
use MeasurementUnit::{MolePerMole, MolePercent};

fn mixture(values: &[f64]) -> Fractions {
    values
        .iter()
        .enumerate()
        .map(|(index, &value)| {
            let mut field =
                Field::new(QuantityKind::MoleFraction, MolePerMole, Some(value)).unwrap();
            field.select(MolePercent).unwrap();
            (ComponentId::from(format!("id-{index}")), field)
        })
        .collect()
}

fn sample() -> Fractions {
    mixture(&[0.22, 0.18, 0.25, 0.35])
}

#[test]
fn partial_vectors_overlay_current_drafts_by_id_and_keep_original_source_coordinates() {
    let mut current = sample();
    current.get_mut(&"id-0".into()).unwrap().replace("21.00");
    for (raw, pos) in [
        ("19\t25\r\n", (1, 2)),
        ("19\r\n25\r\n", (2, 1)),
        ("19\n25", (2, 1)),
    ] {
        let table = preview(&current, "id-1", "mol%", raw).unwrap();
        assert!(table.valid);
        assert_eq!(table.rows.len(), 1);
        let cells = &table.rows[0].cells;
        assert_eq!(cells[0].source_row, None);
        assert_eq!(cells[2].component_id, "id-2");
        assert_eq!(cells[2].source_row, Some(pos.0));
        assert_eq!(cells[2].source_column, Some(pos.1));
        let next = candidate(&current, &table, 0).unwrap();
        assert_eq!(next[&"id-0".into()].text(), "21.00");
        assert_eq!(next[&"id-1".into()].candidate().unwrap(), 0.19);
        assert_eq!(next[&"id-3".into()], current[&"id-3".into()]);
        assert_eq!(current[&"id-1".into()].candidate().unwrap(), 0.18);
    }
}

#[test]
fn unit_is_explicit_conversion_preserves_si_and_rejects_conflicts() {
    let current = sample();
    let raw = "0.23\t0.17\t0.25\t0.35";
    let wrong = preview(&current, "id-0", "mol%", raw).unwrap();
    assert!(!wrong.valid);
    assert!((wrong.rows[0].total.unwrap() - 0.01).abs() < 1e-15);
    let table = preview(&current, "id-0", "mol/mol", raw).unwrap();
    let next = candidate(&current, &table, 0).unwrap();
    let first = &next[&"id-0".into()];
    assert_eq!(first.text(), "23");
    assert_eq!(first.input_unit(), MolePercent);
    assert_eq!(first.original(), Some(0.22));
    assert_eq!(first.candidate().unwrap(), 0.23);
    let conflict = preview(&current, "id-0", "mol%", "0.22 mol/mol\t18 mol%").unwrap();
    assert!(!conflict.valid);
    assert!(conflict.rows[0].cells[0].error.is_some());
    assert!(conflict.rows[0].cells[1].error.is_none());
    let mut si = current;
    for field in si.values_mut() {
        field.select(MolePerMole).unwrap();
    }
    let table = preview(&si, "id-0", "mol%", "4e1\t0").unwrap();
    let next = candidate(&si, &table, 0).unwrap();
    assert_eq!(next[&"id-0".into()].text(), "0.4");
    assert_eq!(next[&"id-1".into()].candidate().unwrap(), 0.0);
}

#[test]
fn identical_display_is_not_reparsed_or_authorized_after_changes() {
    let mut current = mixture(&[0.007, 0.993]);
    let first = &current[&"id-0".into()];
    let reparsed = first.text().parse::<f64>().unwrap() / 100.0;
    assert_ne!(reparsed, first.candidate().unwrap());
    let table = preview(&current, "id-0", "mol%", first.text()).unwrap();
    assert_eq!(candidate(&current, &table, 0).unwrap(), current);
    current.get_mut(&"id-1".into()).unwrap().replace("99.300");
    assert!(candidate(&current, &table, 0).is_err());
    current.remove(&"id-1".into());
    assert!(candidate(&current, &table, 0).is_err());
}

#[test]
fn new_blank_components_require_explicit_values_and_use_the_apply_tolerance() {
    let mut current = mixture(&[0.7, 0.3]);
    let mut blank = Field::new(QuantityKind::MoleFraction, MolePerMole, None).unwrap();
    blank.select(MolePercent).unwrap();
    current.insert("id-2".into(), blank);
    let missing = preview(&current, "id-0", "mol/mol", "0.7\t0.3").unwrap();
    assert!(!missing.valid);
    let table = preview(&current, "id-0", "mol/mol", "0.007\t0.993\t0").unwrap();
    let next = candidate(&current, &table, 0).unwrap();
    assert_eq!(next[&"id-0".into()].candidate().unwrap(), 0.007);
    assert_eq!(next[&"id-2".into()].candidate().unwrap(), 0.0);
    assert!(next[&"id-2".into()].dirty());
    let near = preview(&current, "id-2", "mol/mol", "5e-10").unwrap();
    assert!(near.valid);
    let over = preview(&current, "id-2", "mol/mol", "2e-9").unwrap();
    assert!(!over.valid);
    assert_eq!(over.rows[0].total, Some(1.0 + 2e-9));
}

#[test]
fn invalid_old_draft_can_be_replaced_but_not_skipped() {
    let mut current = sample();
    current.get_mut(&"id-0".into()).unwrap().replace("1e-");
    let partial = preview(&current, "id-1", "mol%", "18\t25").unwrap();
    assert!(!partial.valid);
    assert_eq!(partial.rows[0].cells[0].source_column, None);
    assert!(partial.rows[0].cells[0].error.is_some());
    assert!(candidate(&current, &partial, 0).is_err());
    let repair = preview(&current, "id-0", "mol/mol", "0.22").unwrap();
    assert!(repair.valid);
    let next = candidate(&current, &repair, 0).unwrap();
    assert!(!next[&"id-0".into()].dirty());
}

#[test]
fn invalid_cells_keep_their_places_and_are_all_reported() {
    let current = sample();
    for raw in ["\t-1\t101\t", "NaN\t0,25\t=1-1\t1e-"] {
        let table = preview(&current, "id-0", "mol%", raw).unwrap();
        assert_eq!(table.rows[0].total, None);
        for (index, cell) in table.rows[0].cells.iter().enumerate() {
            assert!(cell.error.is_some());
            assert_eq!(cell.source_column, Some(index + 1));
        }
        assert!(candidate(&current, &table, 0).is_err());
    }
    let blank = preview(&current, "id-0", "mol%", "40\n\n").unwrap();
    assert!(blank.rows[0].cells[1].error.is_some());
    assert_eq!(blank.rows[0].cells[1].source_row, Some(2));
    assert!(!blank.valid);
}

#[test]
fn structural_errors_never_wrap_or_shift_a_recipe() {
    let current = sample();
    for raw in [
        "",
        "1\r2",
        "1\t2\n3",
        "1\t2\n3\t4",
        "1\n2\n3\n4\n5",
        "1\t2\t3\t4\t5",
    ] {
        assert!(preview(&current, "id-0", "mol%", raw).is_err());
    }
    for raw in ["18\t25", "18\n25", "22\t18\t25\t35\n23\t17\t25\t35"] {
        assert!(preview(&current, "id-3", "mol%", raw).is_err());
    }
    assert!(preview(&current, "id-4", "mol%", "22").is_err());
    assert!(preview(&current, "id-0", "Pa", "22").is_err());
    assert!(preview(&current, "id-0", "mol%", &"1".repeat(1025)).is_err());
    assert!(preview(&current, "id-0", "mol%", &"1".repeat(MAX_BYTES + 1)).is_err());
    let too_many = "22\t18\t25\t35\n".repeat(MAX_CELLS / 4 + 1);
    assert!(preview(&current, "id-0", "mol%", &too_many).is_err());
}

#[test]
fn last_error_blocks_even_the_first_recipe_and_internal_state_is_not_serialized() {
    let current = sample();
    let mut raw = (1..=64)
        .map(|n| format!("{n}\t{}\t20\t10", 70 - n))
        .collect::<Vec<_>>()
        .join("\n");
    let valid = preview(&current, "id-0", "mol%", &raw).unwrap();
    assert!(valid.valid);
    assert_eq!(valid.rows.len(), 64);
    assert_eq!(
        candidate(&current, &valid, 63).unwrap()[&"id-0".into()].text(),
        "64"
    );
    assert!(candidate(&current, &valid, 64).is_err());
    let json = serde_json::to_value(&valid).unwrap();
    assert!(json.get("before").is_none());
    assert!(json["rows"][0].get("next").is_none());
    assert_eq!(json["rows"][63]["cells"][3]["sourceRow"], 64);
    raw.push('x');
    let invalid = preview(&current, "id-0", "mol%", &raw).unwrap();
    assert!(!invalid.valid);
    let last = &invalid.rows[63].cells[3];
    assert_eq!(last.source_row, Some(64));
    assert_eq!(last.source_column, Some(4));
    assert!(last.error.is_some());
    assert!(candidate(&current, &invalid, 0).is_err());
}
