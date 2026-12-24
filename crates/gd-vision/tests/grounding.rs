use gd_vision::{
    image_size, parse_pair, parse_pairs, parse_yes, to_pixels, Convention, ImageSize, PixelPoint,
};
const SIZE: ImageSize = ImageSize {
    width: 1280,
    height: 800,
};

#[test]
fn conventions_convert_and_reject_out_of_bounds() {
    assert_eq!(
        to_pixels(500.0, 500.0, SIZE, Convention::Norm1000),
        Some(PixelPoint { x: 640.0, y: 400.0 })
    );
    assert_eq!(
        to_pixels(250.0, 500.0, SIZE, Convention::Norm1000Yx),
        Some(PixelPoint { x: 640.0, y: 200.0 })
    );
    assert_eq!(
        to_pixels(0.5, 0.25, SIZE, Convention::Norm1),
        Some(PixelPoint { x: 640.0, y: 200.0 })
    );
    assert_eq!(
        to_pixels(10.0, 20.0, SIZE, Convention::Pixels),
        Some(PixelPoint { x: 10.0, y: 20.0 })
    );
    assert_eq!(to_pixels(2000.0, 2000.0, SIZE, Convention::Norm1000), None);
    assert_eq!(to_pixels(2000.0, 2000.0, SIZE, Convention::Pixels), None);
    assert_eq!(to_pixels(-1.0, 0.0, SIZE, Convention::Norm1), None);
}

#[test]
fn parses_json_labelled_bare_and_multiple() {
    assert_eq!(
        parse_pair(r#"{"x":250,"y":500}"#, SIZE, Convention::Norm1000),
        Some(PixelPoint { x: 320.0, y: 400.0 })
    );
    assert_eq!(
        parse_pair("x=250, y=500", SIZE, Convention::Norm1000),
        Some(PixelPoint { x: 320.0, y: 400.0 })
    );
    assert_eq!(parse_pair("no point", SIZE, Convention::Norm1000), None);
    let many = parse_pairs(
        r#"[{"x":0,"y":0},{"x":1000,"y":1000}]"#,
        SIZE,
        Convention::Norm1000,
    );
    assert_eq!(
        many,
        vec![
            PixelPoint { x: 0.0, y: 0.0 },
            PixelPoint {
                x: 1280.0,
                y: 800.0
            }
        ]
    );
    let lines = parse_pairs("100 200\nnot a point\n300 400", SIZE, Convention::Pixels);
    assert_eq!(lines.len(), 2);
}

#[test]
fn yes_no_and_convention_names() {
    assert_eq!(parse_yes("Yes, the button is visible"), Some(true));
    assert_eq!(parse_yes("no"), Some(false));
    assert_eq!(parse_yes("是"), Some(true));
    assert_eq!(parse_yes("maybe"), None);
    assert_eq!(
        Convention::parse("Norm1000YX"),
        Some(Convention::Norm1000Yx)
    );
    assert_eq!(Convention::parse("bogus"), None);
}

#[test]
fn image_size_png_and_jpeg() {
    let mut png = vec![0u8; 24];
    png[0..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    png[16..20].copy_from_slice(&1280u32.to_be_bytes());
    png[20..24].copy_from_slice(&800u32.to_be_bytes());
    assert_eq!(image_size(&png), Some(SIZE));
    let jpeg = [
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x03, 0x20, 0x05, 0x00, 0xFF, 0xD9,
    ];
    assert_eq!(
        image_size(&jpeg),
        Some(ImageSize {
            width: 1280,
            height: 800
        })
    );
    assert_eq!(image_size(b"not an image"), None);
}
