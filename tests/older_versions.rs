//! Records met in eDrawings streams between HSF 8.05 and 14.50: the LOD
//! options of Rendering Options and the byte-format image at 13.05. All
//! streams are built here.
use hsf_core::*;

fn parsed_with(
    body: &[u8],
    version: &str,
    options: &ParseOptions,
) -> Result<ParseOutcome<HsfDocument>, HsfError> {
    parse(
        &[format!(";; HSF V{version} \n").as_bytes(), body].concat(),
        options,
        &mut Budget::new(Limits::default()),
    )
}
fn parsed(body: &[u8], version: &str) -> Result<ParseOutcome<HsfDocument>, HsfError> {
    parsed_with(
        body,
        version,
        &ParseOptions {
            mode: ParseMode::Strict,
            ..Default::default()
        },
    )
}
fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// Rendering Options with LOD options on: the two words, the LOD mask and
/// value, then `operands`.
fn lod(mask: u32, value: u32, operands: &[u8]) -> Vec<u8> {
    let mut b = vec![b'R'];
    for word in [0x0400_0000u32, 0x0400_0000, mask, value] {
        b.extend(word.to_le_bytes());
    }
    b.extend(operands);
    b
}
fn field<'a>(p: &'a ParseOutcome<HsfDocument>, name: &str) -> &'a [u8] {
    let layout = p.data.records[0].rendering().unwrap();
    let f = layout
        .fields
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("{name}"));
    p.data.source_bytes(&f.source).unwrap()
}

#[test]
fn lod_options_take_the_fields_their_mask_and_value_select() {
    // The fallback alone, as an eDrawings assembly writes it at 12.00.
    let record = lod(0x20000, 0x20000, &[2]);
    let p = parsed(&[&record[..], &[0]].concat(), "12.00").unwrap();
    assert_eq!(p.data.records[0].source.length, record.len() as u64);
    assert_eq!(field(&p, "lod_fallback"), [2]);
    assert_eq!(field(&p, "lod_options_mask"), 0x20000u32.to_le_bytes());

    // Fields in the reference order: algorithm (mask), explicit bounding,
    // cutoffs, clamp, fallback, maximum degree (mask and value); minimum
    // triangle count, levels, ratios, thresholds and their type (mask), then
    // the usefulness heuristic (mask and value).
    let mask = 0x80000
        | 0x80
        | 0x10000
        | 0x800
        | 0x20000
        | 0x2000
        | 0x400
        | 0x1000
        | 0x100
        | 0x200
        | 0x8000;
    let mut operands = vec![1];
    operands.extend(floats(&[0., 0., 0., 1., 1., 1.]));
    operands.push(2);
    operands.extend(floats(&[0.5, 0.25]));
    operands.extend([3, 4]);
    operands.extend(7i32.to_le_bytes());
    operands.extend(9i32.to_le_bytes());
    operands.push(5);
    operands.push(1);
    operands.extend(floats(&[0.75]));
    operands.push(2);
    operands.extend(floats(&[1., 2.]));
    operands.extend([3, 6]);
    let record = lod(mask, mask, &operands);
    let p = parsed(&[&record[..], &[0]].concat(), "12.00").unwrap();
    assert_eq!(p.data.records[0].source.length, record.len() as u64);
    assert_eq!(field(&p, "lod_calculation_cutoff").len(), 8);
    assert_eq!(field(&p, "lod_max_degree"), 7i32.to_le_bytes());
    assert_eq!(field(&p, "lod_min_triangle_count"), 9i32.to_le_bytes());
    assert_eq!(field(&p, "lod_threshold_type"), [3]);
    assert_eq!(field(&p, "lod_usefulness_heuristic"), [6]);
    // Fields selected by mask and value are absent when the value is off;
    // those selected by the mask alone stay.
    let record = lod(0x20000 | 0x1000, 0, &[5]);
    let p = parsed(&[&record[..], &[0]].concat(), "12.00").unwrap();
    assert_eq!(field(&p, "lod_levels"), [5]);
    // The threshold type is absent before 9.08.
    let mut old = vec![2];
    old.extend(floats(&[1., 2.]));
    let record = lod(0x200, 0x200, &old);
    let p = parsed(&[&record[..], &[0]].concat(), "8.05").unwrap();
    assert_eq!(p.data.records[0].source.length, record.len() as u64);

    let code = |body: Vec<u8>, version: &str| parsed(&body, version).unwrap_err().diagnostic.code;
    // Unknown LOD bits stop; later versions accept the fallback alone.
    assert_eq!(
        code(lod(0x20_0000, 0, &[0]), "12.00"),
        "hsf.rendering_lod_mask"
    );
    let fallback = [&lod(0x20000, 0x20000, &[2])[..], &[0]].concat();
    assert!(parsed(&fallback, "19.10").is_ok());
    assert_eq!(
        code(
            [&lod(0x20000 | 0x1000, 0x20000, &[2, 5])[..], &[0]].concat(),
            "19.10"
        ),
        "hsf.rendering_lod_mask"
    );
    // NURBS options keep stopping at the record.
    let mut nurbs = vec![b'R'];
    for word in [0x0800_0000u32, 0x0800_0000] {
        nurbs.extend(word.to_le_bytes());
    }
    assert_eq!(code(nurbs, "12.00"), "hsf.rendering_options_mask");
    for n in 1..record.len() {
        assert_eq!(code(record[..n].to_vec(), "8.05"), "hsf.truncated_operand");
    }
}

#[test]
fn byte_format_image_profile_covers_13_05() {
    // A named RGBA image stored as uncompressed rows, format in one byte.
    let mut image = vec![b'i'];
    image.extend(floats(&[0., 0., 0.]));
    image.extend([0xa3, 2, b'i', b'm']);
    image.extend(2u32.to_le_bytes());
    image.extend(1u32.to_le_bytes());
    image.push(0);
    image.extend([1, 2, 3, 255, 4, 5, 6, 255]);
    let options = ParseOptions {
        image_profile: ImageProfile::U32RgbaJpegV1,
        ..Default::default()
    };
    let body = [&image[..], &[0]].concat();
    let p = parsed_with(&body, "13.05", &options).unwrap();
    let layout = p.data.records[0].image().unwrap();
    assert_eq!(
        (
            &*layout.profile,
            layout.width,
            layout.height,
            layout.data.length
        ),
        ("byte_rgba_v1", 2, 1, 8)
    );
    assert_eq!(&*p.data.records[1].kind, "termination");
    // The neighbouring profiles without an observed image keep stopping.
    for version in ["10.02", "12.00", "12.15", "14.50"] {
        let p = parsed_with(&body, version, &options).unwrap();
        assert_eq!(p.diagnostics[0].code, "hsf.image_profile", "{version}");
    }
}
