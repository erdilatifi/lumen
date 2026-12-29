use serde_json::Value;

#[test]
fn every_path_parameter_is_written_in_its_route() {
    let description: Value = serde_json::from_str(&lumen_server::api::openapi_json()).unwrap();
    let mut misplaced = Vec::new();
    for (route, operations) in description["paths"].as_object().unwrap() {
        for (method, operation) in operations.as_object().unwrap() {
            for parameter in operation["parameters"].as_array().into_iter().flatten() {
                let name = parameter["name"].as_str().unwrap();
                if parameter["in"] == "path" && !route.contains(&format!("{{{name}}}")) {
                    misplaced.push(format!("{method} {route}: {name}"));
                }
            }
        }
    }
    assert!(misplaced.is_empty(), "{misplaced:?}");
}
