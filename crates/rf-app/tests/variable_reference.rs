use rf_app::variable_reference::{
    CreationRequirement::{Current, Matches, Saved},
    ObjectIdentities,
    ReferenceTargetError::*,
    VariableField, VariableId, VariableReferenceQuery, VariableSection,
};
use rf_app::{DocumentMetadata, FlowsheetDocument, flow_objects::ObjectId};
use rf_model::{FlowObjectIdentities, Flowsheet, MaterialStreamState, ObjectCreationId, UnitNode};

fn document() -> FlowsheetDocument {
    let mut flow = Flowsheet::new("flow");
    flow.insert_unit(UnitNode::new("a", "same", "heater", vec![]))
        .unwrap();
    flow.insert_stream(MaterialStreamState::new("a", "same"))
        .unwrap();
    FlowsheetDocument::new(
        flow,
        DocumentMetadata::new("doc", "Test", std::time::UNIX_EPOCH),
    )
}

#[test]
fn current_saved_and_expected_ids_are_scoped_to_live_objects_of_the_right_kind() {
    let doc = document();
    let unit = ObjectId::Unit("a".into());
    let stream = ObjectId::Stream("a".into());
    let deleted = ObjectId::Unit("deleted".into());
    let old = ObjectCreationId::from_random_bytes([1; 16]);
    let new = ObjectCreationId::from_random_bytes([2; 16]);
    let liquid = ObjectCreationId::from_random_bytes([3; 16]);
    let allocated = FlowObjectIdentities {
        units: [
            ("a".into(), new.clone()),
            (
                "deleted".into(),
                ObjectCreationId::from_random_bytes([4; 16]),
            ),
        ]
        .into(),
        streams: [("a".into(), liquid.clone())].into(),
    };
    let mut saved = allocated.clone();
    saved.units.insert("a".into(), old.clone());
    let query = VariableReferenceQuery {
        document: &doc,
        identities: Some(ObjectIdentities {
            allocated: &allocated,
            saved: &saved,
        }),
    };
    assert_eq!(query.creation_id(&unit, Current), Ok(&new));
    assert_eq!(query.creation_id(&unit, Saved), Err(ObjectNotSaved));
    assert_eq!(
        query.creation_id(&unit, Matches(&old)),
        Err(ObjectRecreated)
    );
    assert_eq!(query.creation_id(&unit, Matches(&new)), Ok(&new));
    assert_eq!(query.creation_id(&stream, Saved), Ok(&liquid));
    assert_eq!(
        query.creation_id(&stream, Matches(&new)),
        Err(ObjectRecreated)
    );
    for requirement in [Current, Saved, Matches(&old)] {
        assert_eq!(query.creation_id(&deleted, requirement), Err(ObjectMissing));
    }
}

#[test]
fn reject_unsupported_fields_before_document_identity_and_object_checks() {
    let doc = document();
    let mut query = VariableReferenceQuery {
        document: &doc,
        identities: None,
    };
    let mut id = VariableId {
        document: "other".into(),
        object: ObjectId::Stream("absent".into()),
        section: VariableSection::Results,
        field: VariableField::Name,
    };
    for field in [
        VariableField::Name,
        VariableField::MoleFraction("a".into()),
        VariableField::OutletPressure,
    ] {
        id.field = field;
        assert_eq!(query.check_target(&id, Current), Err(UnsupportedField));
    }
    id.field = VariableField::MolarFlow;
    assert_eq!(query.check_target(&id, Current), Err(DifferentDocument));
    id.document = doc.metadata.document_id.clone();
    assert_eq!(query.check_target(&id, Current), Err(IdentitiesUnavailable));
    let empty = FlowObjectIdentities::default();
    query.identities = Some(ObjectIdentities {
        allocated: &empty,
        saved: &empty,
    });
    assert_eq!(query.check_target(&id, Saved), Err(ObjectMissing));
}
