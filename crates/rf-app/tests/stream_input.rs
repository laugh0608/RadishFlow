use rf_app::{CompositionError, StreamInput, StreamInputError, validate_stream_composition};
use rf_model::MaterialStreamState;

#[test]
fn si_bounds_are_the_same_for_validation_and_application() {
    let mut stream = MaterialStreamState::new("s", "Feed");
    let saved = stream.clone();
    assert_eq!(
        StreamInput::OverallMoleFraction {
            component_id: "",
            value: 1.0
        }
        .apply(&mut stream),
        Err(StreamInputError::EmptyComponentId)
    );
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
        for edit in [
            StreamInput::TemperatureK(bad),
            StreamInput::PressurePa(bad),
            StreamInput::TotalMolarFlowMolS(bad),
            StreamInput::OverallMoleFraction {
                component_id: "a",
                value: bad,
            },
        ] {
            assert_eq!(
                edit.validate_for(&stream),
                Err(StreamInputError::InvalidScalar)
            );
            assert_eq!(
                edit.apply(&mut stream),
                Err(StreamInputError::InvalidScalar)
            );
            assert_eq!(stream, saved);
        }
    }
    for edit in [
        StreamInput::TemperatureK(0.0),
        StreamInput::PressurePa(0.0),
        StreamInput::OverallMoleFraction {
            component_id: "a",
            value: 1.01,
        },
    ] {
        assert_eq!(
            edit.apply(&mut stream),
            Err(StreamInputError::InvalidScalar)
        );
    }
    assert_eq!(
        StreamInput::Name(" \t").apply(&mut stream),
        Err(StreamInputError::EmptyName)
    );
    assert_eq!(stream, saved);
    StreamInput::Name("new feed").apply(&mut stream).unwrap();
    StreamInput::TemperatureK(300.0).apply(&mut stream).unwrap();
    StreamInput::PressurePa(200000.0)
        .apply(&mut stream)
        .unwrap();
    StreamInput::TotalMolarFlowMolS(0.0)
        .apply(&mut stream)
        .unwrap();
    assert_eq!(stream.name, "new feed");
    assert_eq!(
        (
            stream.temperature_k,
            stream.pressure_pa,
            stream.total_molar_flow_mol_s
        ),
        (300.0, 200000.0, 0.0)
    );
}

#[test]
fn mixture_checks_use_the_replacement_and_allow_unfinished_normalization() {
    use StreamInput::OverallMoleFraction as Fraction;
    let mut stream = MaterialStreamState::new("s", "Feed");
    assert_eq!(
        validate_stream_composition(&stream.overall_mole_fractions),
        Err(CompositionError::Empty)
    );
    Fraction {
        component_id: "a",
        value: 1.0,
    }
    .apply(&mut stream)
    .unwrap();
    let zero_a = Fraction {
        component_id: "a",
        value: 0.0,
    };
    assert!(zero_a.validate_value().is_ok());
    let before = stream.clone();
    assert_eq!(
        zero_a.apply(&mut stream),
        Err(StreamInputError::Composition(CompositionError::ZeroTotal))
    );
    assert_eq!(stream, before);
    Fraction {
        component_id: "b",
        value: 0.25,
    }
    .apply(&mut stream)
    .unwrap();
    zero_a.apply(&mut stream).unwrap();
    assert_eq!(stream.overall_mole_fractions[&"a".into()], 0.0);
    assert_eq!(stream.overall_mole_fractions[&"b".into()], 0.25);
    stream.overall_mole_fractions.insert("a".into(), -1.0);
    assert_eq!(zero_a.validate_for(&stream), Ok(()));
    let before = stream.clone();
    assert_eq!(
        Fraction {
            component_id: "b",
            value: 1.0
        }
        .apply(&mut stream),
        Err(StreamInputError::Composition(
            CompositionError::InvalidFraction
        ))
    );
    assert_eq!(stream, before);
    zero_a.apply(&mut stream).unwrap();
    assert!(validate_stream_composition(&stream.overall_mole_fractions).is_ok());
}
