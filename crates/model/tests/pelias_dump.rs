use model::{Layer, LicenseFamily, Place};

fn docs() -> Vec<Result<Place, model::DocError>> {
    include_str!("fixtures/belgium.ndjson").lines().map(Place::from_pelias_json).collect()
}

#[test]
fn osm_address_with_hierarchy() {
    let p = docs().remove(0).unwrap();
    assert_eq!(p.gid.to_string(), "openstreetmap:address:node/2418234401");
    assert_eq!(p.center.x(), 4.355);
    assert_eq!(p.center.y(), 50.852);
    assert_eq!(p.address.unwrap().zip, ["1000"]);
    let country = &p.parent["country"][0];
    assert_eq!((country.id.as_str(), country.abbr.as_deref()), ("85632997", Some("BEL")));
    assert_eq!(p.parent["locality"][0].abbr, None);
    assert_eq!(p.family, LicenseFamily::Odbl);
    assert_eq!(p.addendum["osm"], r#"{"wheelchair":"yes"}"#);
}

#[test]
fn wof_locality_names_bbox_population() {
    let p = docs().remove(1).unwrap();
    assert_eq!(p.layer(), Layer::Locality);
    assert_eq!(p.name["default"], ["Brussels", "Bruxelles"]);
    assert_eq!(p.name["nl"], ["Brussel"]);
    let b = p.bbox.unwrap();
    assert_eq!((b.min().x, b.min().y, b.max().x, b.max().y), (4.29, 50.79, 4.43, 50.91));
    assert_eq!((p.popularity, p.population), (5000, 1191604));
    assert_eq!(p.family, LicenseFamily::Open);
}

#[test]
fn bare_source_and_colon_in_id() {
    let p = docs().remove(2).unwrap();
    assert_eq!(p.gid.id, "be/wal/bosa-region-wallonia-fr:5f1c");
    assert_eq!(p.category, ["food"]);
    assert!(p.parent.is_empty());
}

#[test]
fn place_without_center_is_refused() {
    let err = docs().remove(3).unwrap_err();
    assert!(err.to_string().contains("no center_point"), "{err}");
}
