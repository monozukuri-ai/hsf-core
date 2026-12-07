# Supported features and limitations

Syntax profiles are selected for HSF **7.00, 8.05, 10.02, 12.00, 12.15, 13.05, 14.50, 16.10, 17.85, 18.00, 19.00, 19.10, 20.90, 21.00 and 21.15**. Availability within
a profile depends on record flags and operands. Unknown framing stops at the
original opcode without searching for later markers. Use `capabilities()` for
the current numeric opcode list and [Getting started](getting-started.md) for
strict/partial behavior.

## Syntax and compression

Supported structural records include termination, comments, file/bounding
information, segment open/close/reopen, includes, styles, references, implicit
tags, user options/values/indices, user index data, segment priority, Pause and
start/stop compression. Some records are framed even when their scene semantics
remain unsupported; Priority (`0`, one i32) is framed and retained but ignored by
the scene, since it orders drawing only. Selectability (`!`, six masks) is
framed and ignored likewise, since it governs picking only. Face Pattern (`P`,
one enumerated byte) is framed and treated as an unevaluated rendering setting.
Callback (opcode 7, a 16-bit length and the settings string) is framed with its
string as the payload and ignored by the scene: it names application routines.
Window (`W`, the left, right, bottom and top of the area a segment is drawn in)
and Window Pattern (`p`, one enumerated byte) are framed and treated as
unevaluated rendering settings; Window stops at 20.90 and later, where its
framing is unverified (`hsf.unsupported_window_precision`).
User Index Data
(`m`, HSF 17.80+ toolkits) is framed as a count followed by interleaved (index,
size, bytes) entries and listed per segment with opaque bytes; producers assign
the index meanings (eDrawings 2026 keeps display names under the index spelled
`name`).

Rendering Options frame up to three mask/value words: the second follows when
bit 31 of the first is set, the third when bit 31 of the second
(`TKO_Rendo_Extended2`) is set, as written by 3DF 20.10 toolkits behind 19.10
headers. Options whose operand position is unverified stop the parse with
`hsf.rendering_options_mask`; switches without operands are accepted. Simple
reflection is framed with the operands its options select, and the
transparency field (selected by the transparency style or options bits of the
second word) with its depth peeling layers and minimum area; its peeling
algorithm and unknown bits stop.

HSF 20.90 (SOLIDWORKS 2025 and 2026 eDrawings) puts one byte right after the
opcode of bounds, cameras, views, modelling matrices, Shells, clip regions,
simple primitives, poly-polylines and images, before their single-precision
operands. Only zero is accepted; any other value stops rather than guessing a
double-precision layout. Include and style references start with a zero byte
there and carry no condition. Otherwise the records are framed as in 19.10.
HSF 21.00 and 21.15 (the Creo 10 and Creo 11 eDrawings publishers) are framed
as 20.90; 17.85 and 18.00 (SOLIDWORKS 2011 and 2012) and 19.00 (the CATIA V5
eDrawings publisher) follow the version-gated rules between 14.50 and 19.10.
HSF 7.00 (early eDrawings writers) follows the rules below 8.05, and 16.10
those between 14.50 and 17.85. HSF 10.02, 12.00 and 13.05 (older eDrawings
writers) and 12.15 (W3D streams) follow the rules between 8.05 and 14.50.

A W3D stream, the 3D section of a DWF or DWFx package, ends its version line
with NUL instead of LF and continues with File Info and the `;W3D V…` comment.
That prologue is the only header without LF that is accepted. W3D streams use
Geometry Attributes (`:`): the records up to the next zero byte set attributes
of the geometry before it, and that zero byte closes the scope instead of
ending the file. The scene leaves such attributes in the syntax records and
reports a scope on modeled geometry (`hsf.geometry_attributes`). Distant Light
(`d`), NURBS Curve (`N`) and the W3D image definition (opcode 0xe0: a name and
the size of an image kept outside the stream) are framed; the scene models
none of them.

Rendering Options frame their LOD options (first-word bit 0x4000000) as `lod_…`
operands: every option of the reference layout up to HSF 15.55, and the
fallback option alone at later versions. NURBS options still stop the parse.

Multiple alternating compressed/uncompressed blocks are supported. Internal
compression uses zlib; nested compression is unsupported. Stop Compression must
end a fully parsed compressed domain, and termination must end the outer file.
Pause preserves segment/tag state and does not substitute for termination.

## Geometry and text

| Feature | Supported result | Boundary |
| --- | --- | --- |
| Shell | Uncompressed f32 points, or trivially quantized points (2–31 bits within a stored box); CS_TRIVIAL 8/16/32-bit face values, including signed strips/fans; connectivity compression (scheme 5, stream layout 2: C/L/E/R/S opcodes, dummy and patched vertices, points quantized within a stored box or stored uncompressed after the stream, quantized normals) | Other point compression, merge opcodes (M, M2), toolkit-supplied boxes, collections and bounding-only Shells are unsupported |
| Shell triangulation | Triangles, convex planar quads, strips and fans, with source-face indices | Holes, larger polygons and non-convex/non-planar/degenerate quads retain arrays but withhold all triangles for that mesh |
| Rectangular Mesh | Uncompressed or trivially quantized row-major points (flags 0/1/8), rows and columns at least 2; two triangles per cell | Other storage profiles and unknown attributes stop framing |
| Null Shell | Placeholder identity plus a unique uncompressed LOD 0 refinement of an already tagged LOD 0 Null Shell | Duplicate updates revoke the binding; other targets and general LOD selection remain unsupported |
| Lines and markers | Line, Polyline and Marker local coordinates | Compressed polyline profiles are unsupported |
| PolyPolyline | Batches with component lengths and unrestricted/zero/shared/per-component axes; trivially quantized points (2–31 bits within a stored box) with the shared or per-component values of one axis in their own quantized block | Quantized batches need an unrestricted axis; quantized values of several axes, three 8-bit axes, global quantization and single-component omission are unsupported |
| Polygon | Ordered vertices with implicit closure, at least three finite points | No appended closing vertex, triangulation or planarity/simple-boundary claim |
| Circle and arc | Three stored control points and an optional explicit center | No fitting, tessellation or projection; explicit flags/centers require 12.15+ |
| Ellipse and elliptical arc | The center and one point on each axis; arcs add their parametric start and end (`limits`) | No fitting, tessellation or projection; unverified at 20.90 and later |
| Text | Local anchor, raw bytes and supported decoded text | Text options require 10.02+; no font selection or glyph layout |

Text supports plain ASCII and explicit ISO-8859-1 (code 0), UTF-16LE (5 and
8), UTF-32LE (6) and UTF-8 (10). Unknown encodings retain bytes with unsupported text
status; malformed Unicode errors without replacement. Text is not normalized and
BOM/NUL values are not stripped. Raw User Options without a verified encoding
have a separate text status and do not alone make generic geometry incomplete.
Text Region stores up to four finite points and raw controls, but region layout
is unevaluated and withholds placements.

## Stored mesh attributes

Full-resolution Shell/Mesh parameters support tuples of **1–128 components**,
with a separate flat `count × width` buffer. Supported encodings are uncompressed
f32 and selected CS_TRIVIAL quantization: Shell uses 2–31 bits per sample; Mesh
uses 8. Width-three/eight-bit samples use direct bytes without word padding;
other quantized tuples use MSB-first fields in little-endian 32-bit words.
Bounds and packed source spans are preserved. Interpolation uses f64 then f32
rounding with exact endpoints; original pre-quantization values are not recovered.

Stored parameters have no inferred UVW, color or spatial meaning. No clamping,
V flip, generated UVs or texture-matrix application occurs. Refinement/nonzero-LOD
parameter sets preserve their own vertex order and prior-tag association; they
do not imply alignment to base vertices or geometry replacement. The bounded
Null Shell update above is the supported geometry-binding exception.

Uncompressed all-vertex normals are retained. Trivially compressed eight-bit
colours on every vertex (attributes 5, 7 and 9, for faces, edges and markers)
are framed and reported as unevaluated attributes. Shell compressed normals support
schemes 1 (XYZ) and 7 (polar), 2–31 bits, producing local f32 vectors with source
and quantization metadata. Polar inclination is measured from +Y. Normals are
not normalized or transformed. At HSF 7.00, scheme 3 (one 8- or 10-bit code per
vertex into the published table of unit vectors, packed to the byte) is framed
and its codes are retained as stored (`VertexNormals.encoding` is
`table_codes`); no vectors are produced from them. Entity User/Unicode Options preserve ordered
fields and decode ASCII/strict UTF-16LE when applicable; product meanings remain
unsupported. Unknown optional attributes still stop at the enclosing opcode.

## Scene and resource interpretation

| Feature | Scope |
| --- | --- |
| Segments and references | Bounded literal paths, optionally rebased through a configured mount path, previously known tags, includes/references (Include Library targets render only through includes), reopen attributes, Repeat Object copies and in-place Null Shell instances |
| Transforms and handedness | Stored modelling matrices and inherited handedness, with local geometry preserved |
| Display attributes | Selected RGB/visibility masks, size/weight units, basic numeric patterns/symbols, text alignment and texture matrices; with `SceneOptions::material_colors`, the diffuse and transmission colors of Color records and color locks |
| Style Segment | Bounded unconditional display inheritance; conditions, conflicts, cycles and unknown effects remain unsupported |
| Custom line styles and glyphs | Selected stored programs and unique file-root bindings; no generated dash/glyph geometry |
| Views and cameras | Ordered metadata; no active-camera selection or projection; 8.05 near-limit framing is unsupported |
| Textures | Definitions, explicit diffuse requests, option decoding and bounded image associations; no final material evaluation |
| Rendering settings | Framed source-backed events and selected typed operands; unevaluated effects withhold placements |
| Images and User Data | Explicit experimental inventory only; disabled by default and rejected in strict mode |

See [Scene data](scene-data.md) for interpretation rules and
[Adapter integration](integrations.md) for experimental profiles.

## Remaining boundaries

This crate does not read outer application containers or infer CAD sheets,
components, configurations, dimension meaning or units. It does not write HSF,
render scenes, load external databases/images/fonts, evaluate clipping/palettes,
or recover final material state. Parsing and synthetic fixture validation do not
establish native application or Viewer compatibility.

Unsupported global state can withhold every placement while retaining local
geometry. Missing or unsupported reference branches may be omitted with explicit
diagnostics. Never treat a partial scene or a complete syntax result as proof
of complete document interpretation.

`SceneOptions.placement = PlacementPolicy::BestEffort` is the one exception to
withholding: in partial mode it traverses the stored tree, matrices and
references anyway and reports `hsf.placement_estimated` with the ignored state.
Those instances are estimates, not verified placements; strict mode rejects the
policy. See [Scene data](scene-data.md#placement-policy).
