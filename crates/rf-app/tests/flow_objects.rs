use rf_app::flow_objects::ObjectId;
use rf_app::{DocumentMetadata, FlowsheetDocument};
use rf_model::{Flowsheet, MaterialStreamState, UnitNode};

#[test]
fn discovery_preserves_typed_ids_and_lookup_order_even_when_names_collide() {
    let mut flow = Flowsheet::new("flow");
    for id in ["b", "a"] {
        flow.insert_stream(MaterialStreamState::new(id, "same"))
            .unwrap();
        flow.insert_unit(UnitNode::new(id, "same", "heater", vec![]))
            .unwrap();
    }
    let document = FlowsheetDocument::new(
        flow,
        DocumentMetadata::new("doc", "Test", std::time::UNIX_EPOCH),
    );
    let objects: Vec<_> = document.flow_objects().collect();
    let expected = [
        (ObjectId::Unit("a".into()), "heater"),
        (ObjectId::Unit("b".into()), "heater"),
        (ObjectId::Stream("a".into()), "material_stream"),
        (ObjectId::Stream("b".into()), "material_stream"),
    ];
    assert_eq!(objects.len(), expected.len());
    for (object, (id, kind)) in objects.into_iter().zip(expected) {
        assert_eq!(object.id, id);
        assert_eq!(object.name, "same");
        assert_eq!(object.kind, kind);
        assert_eq!(document.flow_object(&id), Some(object));
        assert_eq!(document.stream_references(&id), Some(vec![]));
    }
    for id in [
        ObjectId::Stream("absent".into()),
        ObjectId::Unit("absent".into()),
    ] {
        assert_eq!(document.flow_object(&id), None);
        assert_eq!(document.stream_references(&id), None);
    }
}
