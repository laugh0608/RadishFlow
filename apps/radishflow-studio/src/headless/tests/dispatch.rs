use super::*;

// A missing body must reach the selected decoder, never a project or a solver.
// Unrecognized commands keep the base error envelope, including execute on v8.
#[test]
fn schema_routes_select_the_error_envelope_before_body_validation() {
    let fixture = Fixture::new();
    for schema in (0..=18).chain([u32::MAX]) {
        let request = json!({"schema_version": schema});
        let (query_exit, query) = fixture.query(request.clone());
        let (execute_exit, execute) = fixture.execute(&request);
        for (command, exit, reply, supported) in [
            ("query", query_exit, query, (3..=17).contains(&schema)),
            (
                "execute",
                execute_exit,
                execute,
                matches!(schema, 3..=7 | 9..=17),
            ),
        ] {
            let label = format!("{command} v{schema}: {reply}");
            assert_eq!(exit, 2, "{label}");
            assert_eq!(
                reply["schema_version"],
                if supported { schema } else { 3 },
                "{label}"
            );
            assert_eq!(reply["error"]["stage"], "request", "{label}");
            let expected = if supported {
                "invalid_request"
            } else {
                "unsupported_version"
            };
            assert_eq!(reply["error"]["code"], expected, "{label}");
        }
    }
}
