use super::Taken;

#[test]
fn later_names_get_a_number_that_no_document_uses() {
    let documents = [
        vec!["name", "city"],
        vec!["name", "name_2", "note", "name"],
        vec!["name", "city"],
    ];
    let mut taken = Taken::new(
        documents
            .iter()
            .flatten()
            .map(|&name| name.to_owned())
            .collect(),
    );
    let placed = documents.map(|names| {
        let names: Vec<_> = names.into_iter().map(str::to_owned).collect();
        let placed = taken.place(&names, |name, number| format!("{name}_{number}"));
        names
            .iter()
            .map(|name| placed[name].clone().unwrap_or_else(|| name.clone()))
            .collect::<Vec<_>>()
    });
    assert_eq!(placed[0], ["name", "city"]);
    assert_eq!(placed[1], ["name_3", "name_2", "note", "name_3"]);
    assert_eq!(placed[2], ["name_4", "city_2"]);
}
