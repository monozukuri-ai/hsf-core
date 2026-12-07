//! W3D streams (the 3D section of DWF packages): the version line ended by NUL,
//! geometry attribute scopes, lights, the W3D image and NURBS curve records,
//! connectivity-compressed Shells whose points follow uncompressed, patched
//! vertices, and the colors of Color records with their locks. All streams are
//! built here.
use hsf_core::*;

fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}
/// The W3D prologue up to the first record of the body.
fn w3d(version: &str, body: &[u8]) -> Vec<u8> {
    [
        format!(";; HSF V{version} \0").as_bytes(),
        b"I\x06\x9a\0\0;W3D V01.00\nI\0\0\0\0",
        body,
    ]
    .concat()
}
fn parsed(data: &[u8], mode: ParseMode) -> Result<ParseOutcome<HsfDocument>, HsfError> {
    parse(
        data,
        &ParseOptions {
            mode,
            ..Default::default()
        },
        &mut Budget::new(Limits::default()),
    )
}
fn scene_of(body: &[u8], options: SceneOptions) -> ParseOutcome<Scene> {
    let mut budget = Budget::new(Limits::default());
    let p = parse(&w3d("12.15", body), &ParseOptions::default(), &mut budget).unwrap();
    scene(&p, &options, &mut budget).unwrap()
}
fn placed(material_colors: bool) -> SceneOptions {
    SceneOptions {
        placement: PlacementPolicy::BestEffort,
        material_colors,
        ..Default::default()
    }
}
fn open(name: &[u8]) -> Vec<u8> {
    [&[b'(', name.len() as u8], name].concat()
}
/// A first-pass Shell of one triangle with uncompressed points.
fn triangle() -> Vec<u8> {
    let mut b = vec![b'S', 0x10, 0];
    b.extend(3u32.to_le_bytes());
    b.extend(floats(&[0., 0., 0., 1., 0., 0., 0., 1., 0.]));
    b.extend([1, 5, 0, 0, 0, 8, 3, 0, 1, 2]);
    b
}
/// A Color record for faces: diffuse and transmission stored as RGB bytes.
fn material(diffuse: [u8; 3], transmission: [u8; 3]) -> Vec<u8> {
    let mut b = vec![b'"', 1, 9, 0];
    b.extend(diffuse);
    b.push(0);
    b.extend(transmission);
    b
}
/// A Color record for faces whose diffuse channel is text.
fn named(text: &[u8]) -> Vec<u8> {
    [&[b'"', 1, 1, text.len() as u8], text].concat()
}
/// Rendering Options locking every channel of the face color.
fn face_lock() -> Vec<u8> {
    let mut b = vec![b'R'];
    for word in [0x0010_0000u32, 0x0010_0000, 4, 4, 1, 1] {
        b.extend(word.to_le_bytes());
    }
    b.extend([0xff, 0x01, 0xff, 0x01]);
    b
}
fn colors(s: &ParseOutcome<Scene>) -> Vec<Option<[u8; 3]>> {
    s.data
        .instances
        .iter()
        .map(|i| i.face_color().map(|a| a.value))
        .collect()
}

#[test]
fn version_line_ended_by_nul_is_accepted_only_before_the_w3d_prologue() {
    let data = w3d("12.15", &[0]);
    let header = read_header(&data).unwrap();
    assert_eq!(
        (header.version.major, header.version.minor, header.byte_len),
        (12, 15, 15)
    );
    assert_eq!(header.text, ";; HSF V12.15");
    let p = parsed(&data, ParseMode::Strict).unwrap();
    assert_eq!(p.status, Status::Complete);
    let kinds: Vec<&str> = p.data.records.iter().map(|r| &*r.kind).collect();
    assert_eq!(kinds, ["file_info", "comment", "file_info", "termination"]);
    assert_eq!(p.data.records[0].value, Some(0x9a06));
    assert_eq!(
        p.data
            .source_bytes(p.data.records[1].payload.as_ref().unwrap()),
        Some(b"W3D V01.00\n".as_slice())
    );
    // 14.50 writers use the same prologue.
    assert_eq!(read_header(&w3d("14.50", &[0])).unwrap().byte_len, 15);

    let invalid = |data: &[u8]| read_header(data).unwrap_err().diagnostic.code;
    // NUL without the prologue, another comment, and a flag word holding LF
    // (a reader that takes the line up to LF would stop inside it).
    assert_eq!(invalid(b";; HSF V12.15 \0"), "hsf.invalid_header");
    assert_eq!(
        invalid(b";; HSF V12.15 \0I\x06\x9a\0\0;HSF V01.00\n\0"),
        "hsf.invalid_header"
    );
    assert_eq!(
        invalid(b";; HSF V12.15 \0I\x0a\x9a\0\0;W3D V01.00\n\0"),
        "hsf.invalid_header"
    );
    assert_eq!(
        invalid(b";; HSF V12.15\0\0I\x06\x9a\0\0;W3D V01.00\n\0"),
        "hsf.invalid_header"
    );
}

#[test]
fn profiles_between_8_05_and_14_50_are_selected() {
    for version in ["10.02", "12.00", "12.15", "13.05"] {
        let data = [format!(";; HSF V{version} \n").as_bytes(), &[0]].concat();
        assert_eq!(
            parsed(&data, ParseMode::Strict).unwrap().status,
            Status::Complete,
            "{version}"
        );
    }
    for version in [(10, 2), (12, 0), (12, 15), (13, 5)] {
        assert!(SYNTAX_VERSIONS.contains(&version));
    }
    let code = parsed(b";; HSF V11.00 \n\0", ParseMode::Strict)
        .unwrap_err()
        .diagnostic
        .code;
    assert_eq!(code, "hsf.unsupported_version");
}

#[test]
fn geometry_attributes_close_at_the_next_zero_byte() {
    // A light, its color, then a scope holding one more color.
    let light = [b"d".as_slice(), &floats(&[0., 0., 1.]), &[1]].concat();
    let body = [
        b"Z".as_slice(),
        &{
            let inner = [
                &open(b"")[..],
                &light,
                &material([1, 2, 3], [0; 3]),
                b":",
                &material([4, 5, 6], [0; 3]),
                &[0, b')', b'z'],
            ]
            .concat();
            let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
            std::io::Write::write_all(&mut z, &inner).unwrap();
            z.finish().unwrap()
        },
        &[0],
    ]
    .concat();
    let p = parsed(&w3d("12.15", &body), ParseMode::Strict).unwrap();
    assert_eq!(p.status, Status::Complete);
    let kinds: Vec<&str> = p.data.records.iter().skip(3).map(|r| &*r.kind).collect();
    assert_eq!(
        kinds,
        [
            "start_compression",
            "open_segment",
            "distant_light",
            "color",
            "geometry_attributes",
            "color",
            "close_geometry_attributes",
            "close_segment",
            "stop_compression",
            "termination"
        ]
    );
    let light = p
        .data
        .records
        .iter()
        .find(|r| r.opcode == b'd')
        .expect("light");
    assert_eq!(light.value, Some(1));
    for opcode in [b':', b'd', b'N', 0xe0] {
        assert!(capabilities().syntax_opcodes.contains(&opcode));
    }

    // Outside a compressed block the closing zero is not the terminator either.
    let plain = [b":".as_slice(), &[0, 0]].concat();
    let p = parsed(&w3d("12.15", &plain), ParseMode::Strict).unwrap();
    let kinds: Vec<&str> = p.data.records.iter().skip(3).map(|r| &*r.kind).collect();
    assert_eq!(
        kinds,
        [
            "geometry_attributes",
            "close_geometry_attributes",
            "termination"
        ]
    );
    // A scope cannot open inside a scope, and an open scope leaves the file
    // without its terminator.
    let code = |body: &[u8]| {
        parsed(&w3d("12.15", body), ParseMode::Strict)
            .unwrap_err()
            .diagnostic
            .code
    };
    assert_eq!(code(b"::\0\0"), "hsf.nested_geometry_attributes");
    assert_eq!(code(b":\0"), "hsf.missing_terminator");
    // Before 11.70 the light carries no options byte.
    let old = [
        b";; HSF V10.02 \n".as_slice(),
        b"d",
        &floats(&[0., 0., 1.]),
        &[0],
    ]
    .concat();
    let p = parsed(&old, ParseMode::Strict).unwrap();
    assert_eq!(p.data.records[0].value, None);
    assert_eq!(p.data.records[0].source.length, 13);
}

#[test]
fn w3d_image_and_nurbs_curve_are_framed() {
    let mut image = vec![0xe0, 3];
    image.extend(b"tex");
    image.extend(256i32.to_le_bytes());
    image.extend(128i32.to_le_bytes());
    image.push(32);
    // Degree 3, four control points, knots (4 + 3 + 1) and both parameters.
    let mut curve = vec![b'N', 0x0e, 3];
    curve.extend(4i32.to_le_bytes());
    curve.extend(floats(&[0.; 12]));
    curve.extend(floats(&[0., 0., 0., 0., 1., 1., 1., 1.]));
    curve.extend(floats(&[0.25, 0.75]));
    // With weights and no knots.
    let mut weighted = vec![b'N', 0x01, 2];
    weighted.extend(3i32.to_le_bytes());
    weighted.extend(floats(&[0.; 9]));
    weighted.extend(floats(&[1., 1., 1.]));
    let body = [&image[..], &curve, &weighted, &[0]].concat();
    let p = parsed(&w3d("12.15", &body), ParseMode::Strict).unwrap();
    let r = &p.data.records[3..];
    assert_eq!(
        (&*r[0].kind, r[0].value, r[0].source.length),
        ("w3d_image", Some(32), image.len() as u64)
    );
    assert_eq!(
        p.data.source_bytes(r[0].payload.as_ref().unwrap()),
        Some(b"tex".as_slice())
    );
    assert_eq!(
        (&*r[1].kind, r[1].value, r[1].source.length),
        ("nurbs_curve", Some(0x030e), curve.len() as u64)
    );
    assert_eq!(r[1].payload.as_ref().unwrap().length, 48);
    assert_eq!(
        (&*r[2].kind, r[2].source.length),
        ("nurbs_curve", weighted.len() as u64)
    );
    assert_eq!(&*r[3].kind, "termination");

    // The scene models neither: no primitive, and one notice for the curves.
    let s = scene_of(&body, placed(false));
    assert!(s.data.primitives.is_empty() && s.data.images.is_empty());
    let notices: Vec<_> = s
        .diagnostics
        .iter()
        .filter(|d| d.code == "hsf.nurbs_curve")
        .collect();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].severity, "warning");

    let code = |body: &[u8]| {
        parsed(&w3d("12.15", body), ParseMode::Strict)
            .unwrap_err()
            .diagnostic
            .code
    };
    // Unknown curve options, a non-finite control point, cut records.
    let mut unknown = curve.clone();
    unknown[1] = 0x10;
    assert_eq!(code(&unknown), "hsf.nurbs_curve_options");
    let mut nan = curve.clone();
    nan[7..11].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(code(&nan), "hsf.nonfinite_nurbs_curve");
    for n in 1..curve.len() {
        assert_eq!(code(&curve[..n]), "hsf.truncated_operand", "{n}");
    }
    for n in 1..image.len() {
        assert_eq!(code(&image[..n]), "hsf.truncated_operand", "{n}");
    }
}

/// A layout-2 connectivity stream that stores no points: header, opcodes and
/// the table of patched vertices.
fn pointless_stream(ops: &[u8], patches: &[(i32, i32)], count: i32) -> Vec<u8> {
    let mut table = vec![];
    table.extend((if patches.is_empty() { 0i32 } else { 0x10 }).to_le_bytes());
    if !patches.is_empty() {
        table.extend((patches.len() as i32 * 2).to_le_bytes());
        let mut previous = 0;
        for (vertex, target) in patches {
            table.extend((vertex - previous).to_le_bytes());
            table.extend(target.to_le_bytes());
            previous = *vertex;
        }
    }
    let mut s = vec![2, 0, 0, 0];
    for n in [ops.len() as i32, table.len() as i32, 0, count, 0] {
        s.extend(n.to_le_bytes());
    }
    s.extend(ops);
    while s.len() % 4 != 0 {
        s.push(0);
    }
    s.extend(table);
    s
}
fn connected(stream: &[u8], points: &[f32]) -> Vec<u8> {
    let mut b = vec![b'S', 0x50, 0, 5];
    b.extend((stream.len() as i32).to_le_bytes());
    b.extend(stream);
    b.extend(floats(points));
    b
}

#[test]
fn connectivity_shell_takes_its_points_after_the_stream() {
    // R then E over a loop of four: (0,1,2), (0,2,3).
    let points = [0., 0., 0., 1., 0., 0., 1., 1., 0., 0., 1., 0.];
    let record = connected(&pointless_stream(&[3, 2], &[], 4), &points);
    let body = [&record[..], &[0]].concat();
    let p = parsed(&w3d("12.15", &body), ParseMode::Strict).unwrap();
    let shell = p.data.records[3].shell().unwrap();
    assert_eq!(shell.vertex_count, 4);
    assert_eq!(shell.vertices.length, 48);
    assert_eq!(shell.connectivity.as_ref().unwrap().points_scheme, 0);
    let s = scene_of(&body, placed(false));
    let m = &s.data.meshes[0];
    assert_eq!(m.vertices[2], [1., 1., 0.]);
    assert_eq!(m.triangles, [[0, 1, 2], [0, 2, 3]]);
    assert!(m.normals.is_empty());

    let code = |record: &[u8]| {
        parsed(&w3d("12.15", &[record, &[0]].concat()), ParseMode::Strict)
            .unwrap_err()
            .diagnostic
            .code
    };
    // The compressed-points flag and the stream's point scheme must agree.
    let mut flagged = record.clone();
    flagged[1] = 0x51;
    assert_eq!(code(&flagged), "hsf.shell_connectivity_points");
    // The points are as many as the stream's header counts.
    assert_eq!(code(&record[..record.len() - 4]), "hsf.truncated_operand");
}

#[test]
fn stream_without_points_still_stores_the_normals() {
    // One triangle (E). The stream's last section holds the three normals
    // alone, as 16-bit absolute codes: the announcement of trailing strip
    // data (2 bits, biased by 1), the absolute and residual counts and one
    // triple per vertex, in big-endian bit fields of little-endian words.
    let codes: [[u32; 3]; 3] = [[0, 0, 65535], [65535, 0, 0], [0, 65535, 0]];
    let mut bits: Vec<bool> = vec![false, true];
    let mut put16 = |value: u32| {
        // Biased by 2^15 - 1.
        let code = value + 32767;
        assert!(code < 65535);
        bits.extend((0..16).rev().map(|i| (code >> i) & 1 == 1));
    };
    put16(3);
    put16(0);
    // A code of 65535 would escape to the next width, so store 0 and 32767
    // (the two ends reachable in sixteen bits: -1 and 0 after the bias).
    for triple in codes {
        for value in triple {
            put16(if value == 0 { 0 } else { 32767 });
        }
    }
    let mut section = vec![];
    for chunk in bits.chunks(32) {
        let word = chunk
            .iter()
            .enumerate()
            .fold(0u32, |w, (i, bit)| w | (u32::from(*bit) << (31 - i)));
        section.extend(word.to_le_bytes());
    }
    // Table: normal widths only (flag 0x80), 16 bits each.
    let mut table = 0x80i32.to_le_bytes().to_vec();
    for _ in 0..3 {
        table.extend(16i32.to_le_bytes());
    }
    let mut s = vec![2, 0, 0, 3];
    for n in [
        1,
        table.len() as i32,
        section.len() as i32,
        3,
        section.len() as i32,
    ] {
        s.extend(n.to_le_bytes());
    }
    s.extend([2, 0, 0, 0]);
    s.extend(&table);
    s.extend(&section);
    let record = connected(&s, &[0., 0., 0., 1., 0., 0., 0., 1., 0.]);
    let scene = scene_of(&[&record[..], &[0]].concat(), placed(false));
    let m = &scene.data.meshes[0];
    assert_eq!(m.triangles, [[0, 1, 2]]);
    assert_eq!(m.vertices[1], [1., 0., 0.]);
    // Codes 0 and 32767 of 65535 span -1..1: -1 and just below zero.
    assert_eq!(m.normals.len(), 3);
    let low = -1.0f32;
    let mid = 32767.0 * (2.0 / 65535.0) - 1.0;
    assert_eq!(m.normals[0], [low, low, mid]);
    assert_eq!(m.normals[1], [mid, low, low]);
    assert_eq!(
        m.vertex_normals.as_ref().map(|n| &*n.encoding),
        Some("connectivity")
    );
}

#[test]
fn patched_vertices_take_the_number_of_the_vertex_they_repeat() {
    // Two triangles the opcodes build apart (E, E): 0,1,2 and 3,4,5. Vertex 3
    // repeats vertex 0, so five points remain and the second triangle is
    // (0,3,4).
    let points = [0., 0., 0., 1., 0., 0., 0., 1., 0., -1., 0., 0., 0., -1., 0.];
    let record = connected(&pointless_stream(&[2, 2], &[(3, 0)], 5), &points);
    let s = scene_of(&[&record[..], &[0]].concat(), placed(false));
    let m = &s.data.meshes[0];
    assert_eq!(m.vertices.len(), 5);
    assert_eq!(m.triangles, [[0, 1, 2], [0, 3, 4]]);

    // Malformed tables are invalid, not a partial result.
    let stop = |stream: Vec<u8>, points: &[f32]| {
        let record = connected(&stream, points);
        let mut budget = Budget::new(Limits::default());
        let data = w3d("12.15", &[&record[..], &[0]].concat());
        let p = parse(&data, &ParseOptions::default(), &mut budget).unwrap();
        scene(&p, &placed(false), &mut budget)
            .unwrap_err()
            .diagnostic
            .code
    };
    // A target beyond the remaining vertices, a vertex patched twice, and
    // an odd number of table words.
    assert_eq!(
        stop(pointless_stream(&[2, 2], &[(3, 5)], 5), &points),
        "hsf.invalid_shell_connectivity"
    );
    assert_eq!(
        stop(
            pointless_stream(&[2, 2], &[(3, 0), (3, 1)], 4),
            &points[..12]
        ),
        "hsf.invalid_shell_connectivity"
    );
    let mut odd = pointless_stream(&[2, 2], &[(3, 0)], 5);
    odd[32..36].copy_from_slice(&1i32.to_le_bytes());
    assert_eq!(stop(odd, &points), "hsf.invalid_shell_connectivity");
}

#[test]
fn color_records_set_colors_only_with_material_colors() {
    let body = [
        &open(b"a")[..],
        &material([10, 20, 30], [0, 0, 0]),
        &triangle(),
        b")",
        &open(b"b"),
        &material([40, 50, 60], [128, 128, 128]),
        &triangle(),
        b")",
        // Text: the stored diffuse color, alone or before a texture; other
        // spellings stay unevaluated.
        &open(b"c"),
        &named(b"diffuse color=(r=1 g=0.5 b=0)"),
        &triangle(),
        b")",
        &open(b"d"),
        &named(b"diffuse color=`r=0 g=0 b=1`,diffuse texture=wood"),
        &triangle(),
        b")",
        &open(b"e"),
        &named(b"red"),
        &triangle(),
        b")",
        &[0],
    ]
    .concat();
    let s = scene_of(&body, placed(true));
    assert_eq!(
        colors(&s),
        [
            Some([10, 20, 30]),
            Some([40, 50, 60]),
            Some([255, 128, 0]),
            Some([0, 0, 255]),
            None
        ]
    );
    let transmissions: Vec<_> = s
        .data
        .instances
        .iter()
        .map(|i| i.face_transmission().map(|a| a.value))
        .collect();
    assert_eq!(
        transmissions,
        [Some([0; 3]), Some([128; 3]), None, None, None]
    );
    // The other channels stay unevaluated: the records are still reported.
    assert_eq!(
        s.diagnostics
            .iter()
            .filter(|d| d.code == "hsf.rendering_semantics")
            .count(),
        5
    );
    // Without the option a Color record sets nothing, as before.
    let s = scene_of(&body, placed(false));
    assert_eq!(colors(&s), [None; 5]);
    assert!(
        s.data
            .instances
            .iter()
            .all(|i| i.face_transmission().is_none())
    );
}

#[test]
fn color_stated_next_to_a_texture_name_colors_the_faces() {
    // W3D streams write a textured face as its color and one quoted texture
    // name, in either order. The texture is not applied; the color is.
    let leaf = |name: &[u8], text: &[u8]| -> Vec<u8> {
        [&open(name)[..], &named(text), &triangle(), b")"].concat()
    };
    let texts: [(&[u8], Option<[u8; 3]>); 12] = [
        (b"r=1 g=0.5 b=0 \"wood\"", Some([255, 128, 0])),
        (
            b"r=0.2 g=0.4 b=0.6 \"a name with spaces\"",
            Some([51, 102, 153]),
        ),
        (b"\"wood\" (r=0 g=1 b=0)", Some([0, 255, 0])),
        (b"R=1 G=1 B=1 \"wood\"", Some([255, 255, 255])),
        // No name, an empty name, two names, an open quote, a tail.
        (b"r=1 g=0.5 b=0", None),
        (b"r=1 g=0.5 b=0 \"\"", None),
        (b"r=1 g=0.5 b=0 \"wood\" \"oak\"", None),
        (b"r=1 g=0.5 b=0 \"wood", None),
        (b"\"wood\" (r=0 g=1 b=0) x", None),
        // Components outside 0..1, a missing component, a name alone.
        (b"r=2 g=0.5 b=0 \"wood\"", None),
        (b"r=1 g=0.5 \"wood\"", None),
        (b"\"wood\"", None),
    ];
    let body = [
        texts
            .iter()
            .enumerate()
            .flat_map(|(i, (text, _))| leaf(format!("t{i}").as_bytes(), text))
            .collect::<Vec<u8>>(),
        vec![0],
    ]
    .concat();
    let s = scene_of(&body, placed(true));
    let expected: Vec<_> = texts.iter().map(|(_, color)| *color).collect();
    assert_eq!(colors(&s), expected);
    // The texture requests are still reported as unevaluated.
    assert_eq!(s.data.instances.len(), texts.len());
    assert!(
        s.diagnostics
            .iter()
            .any(|d| d.code == "hsf.rendering_semantics")
    );
    // Without the option the records set nothing.
    let s = scene_of(&body, placed(false));
    assert!(colors(&s).iter().all(Option::is_none));

    // A stated color replaces the color inherited from the segment above; a
    // name alone sets none, so the color above stays in effect.
    let body = [
        &open(b"part")[..],
        &material([10, 20, 30], [0; 3]),
        &triangle(),
        &leaf(b"stated", b"r=1 g=1 b=1 \"wood\""),
        &leaf(b"named", b"\"wood\""),
        b")",
        &[0],
    ]
    .concat();
    let s = scene_of(&body, placed(true));
    assert_eq!(
        colors(&s),
        [
            Some([10, 20, 30]),
            Some([255, 255, 255]),
            Some([10, 20, 30])
        ]
    );
}

#[test]
fn locked_color_overrides_the_segments_below_until_it_is_locked_again() {
    // parent: lock + red
    //   plain:  blue           -> red (overridden)
    //   again:  lock + green   -> green (its own lock)
    //     deep: white          -> green
    //   bare:   (no color)     -> red
    let child = |name: &[u8], records: &[u8], inner: &[u8]| -> Vec<u8> {
        [&open(name)[..], records, &triangle(), inner, b")"].concat()
    };
    let deep = child(b"deep", &material([255, 255, 255], [0; 3]), &[]);
    let body = [
        &open(b"parent")[..],
        &face_lock(),
        &material([255, 0, 0], [200, 200, 200]),
        &child(b"plain", &material([0, 0, 255], [0; 3]), &[]),
        &child(
            b"again",
            &[face_lock(), material([0, 255, 0], [0; 3])].concat(),
            &deep,
        ),
        &child(b"bare", &[], &[]),
        b")",
        &[0],
    ]
    .concat();
    let s = scene_of(&body, placed(true));
    assert_eq!(
        colors(&s),
        [
            Some([255, 0, 0]),
            Some([0, 255, 0]),
            Some([0, 255, 0]),
            Some([255, 0, 0])
        ]
    );
    // The transmission is locked with the color.
    let transmissions: Vec<_> = s
        .data
        .instances
        .iter()
        .map(|i| i.face_transmission().map(|a| a.value))
        .collect();
    assert_eq!(
        transmissions,
        [Some([200; 3]), Some([0; 3]), Some([0; 3]), Some([200; 3])]
    );
    assert!(
        s.data
            .instances
            .iter()
            .all(|i| i.display.color_locks & 1 != 0)
    );
    // Without the option, locks change nothing: no color comes from a Color
    // record at all.
    let s = scene_of(&body, placed(false));
    assert_eq!(colors(&s), [None; 4]);
    assert!(s.data.instances.iter().all(|i| i.display.color_locks == 0));
}

#[test]
fn attributes_of_one_geometry_do_not_reach_the_segment() {
    let rgb = |mask: u8, color: [u8; 3]| -> Vec<u8> { [&[b'~', mask][..], &color].concat() };
    let body = [
        &open(b"a")[..],
        &rgb(1, [1, 2, 3]),
        &triangle(),
        b":",
        &rgb(1, [9, 9, 9]),
        &[0],
        &triangle(),
        b")",
        &[0],
    ]
    .concat();
    let s = scene_of(&body, placed(false));
    // Both Shells keep the segment's color; the scope is reported once.
    assert_eq!(colors(&s), [Some([1, 2, 3]); 2]);
    assert_eq!(
        s.diagnostics
            .iter()
            .filter(|d| d.code == "hsf.geometry_attributes")
            .count(),
        1
    );
    // A scope after a record the scene does not model (a light) is silent.
    let light = [b"d".as_slice(), &floats(&[0., 0., 1.]), &[1]].concat();
    let body = [&light[..], b":", &rgb(1, [9, 9, 9]), &[0, 0]].concat();
    let s = scene_of(&body, placed(false));
    assert!(
        s.diagnostics
            .iter()
            .all(|d| d.code != "hsf.geometry_attributes")
    );
    assert_eq!(s.data.processed_records, 8);
    // Anything but an attribute inside a scope stops the scene there.
    let body = [&triangle()[..], b":", &open(b"x"), b")", &[0, 0]].concat();
    let s = scene_of(&body, placed(false));
    assert!(
        s.diagnostics
            .iter()
            .any(|d| d.code == "hsf.geometry_attributes_record")
    );
    assert_eq!(s.data.processed_records, 5);
}
