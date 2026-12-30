//! TypeScript declarations of the IR types (feature `typescript`), which
//! `examples/generate-ir-types.rs` writes to `web/src/ir/ir.generated.ts`.
//!
//! The macros that read the IR also declare it, so the declarations follow
//! the wire format:
//! - `wire_struct!` declares an object type with the member names it reads.
//!   Members that the IR may omit are optional.
//! - `wire_keyword!` declares the union of its keywords.
//! - The unions that the engine reads by hand declare themselves with
//!   `union_type!`.
//!
//! Member and payload types come from the Rust types through [`TypeScript`].
//! Member docs come from the doc comments of the fields in the IR sources.
//! Every variant must be declared, or the declarations don't compile; a new
//! field must be read, or the engine doesn't compile. The layout matches the
//! file that `ts-rs` 12 wrote before.

/// A type as members, arrays and unions refer to it.
pub trait TypeScript {
    /// The type of a required member or a payload.
    fn reference() -> String;

    /// The type of a member that the IR may omit: an `Option` stands for
    /// the omission and drops out.
    fn omittable() -> String {
        Self::reference()
    }
}

/// A type that `ir.generated.ts` declares by name.
pub trait Declaration {
    /// `type Name = …;`
    fn declaration() -> Result<String, String>;
}

/// A type that the IR writes as a JSON object.
pub trait Object {
    /// The members of the object type, each followed by `, `.
    fn members() -> Result<String, String>;
}

macro_rules! primitives {
    ($($type:ty => $name:literal),+ $(,)?) => {
        $(impl TypeScript for $type {
            fn reference() -> String {
                $name.to_owned()
            }
        })+
    };
}

// The IR reads 64-bit integers as JSON numbers within ±(2^53 − 1).
primitives! {
    bool => "boolean",
    String => "string",
    u8 => "number",
    u16 => "number",
    u32 => "number",
    i32 => "number",
    i64 => "number",
    f32 => "number",
    f64 => "number",
}

// The engine only reads documents, so callers can pass readonly lists.
impl<T: TypeScript> TypeScript for Vec<T> {
    fn reference() -> String {
        format!("ReadonlyArray<{}>", T::reference())
    }
}

impl<T: TypeScript> TypeScript for Option<T> {
    fn reference() -> String {
        format!("{} | null", T::reference())
    }

    fn omittable() -> String {
        T::reference()
    }
}

impl<T: TypeScript> TypeScript for Box<T> {
    fn reference() -> String {
        T::reference()
    }

    fn omittable() -> String {
        T::omittable()
    }
}

/// Appends one member of an object type: the docs of the Rust field, the
/// member's name and the type of the field that `_select` returns.
pub(crate) fn member<S, T: TypeScript>(
    members: &mut String,
    (object, field): (&str, &str),
    name: &str,
    optional: bool,
    _select: fn(&S) -> &T,
) -> Result<(), String> {
    let docs = field_docs(object, field)?;
    if !docs.is_empty() {
        members.push_str("\n/**\n");
        for line in docs {
            members.push_str(" *");
            members.push_str(line);
            members.push('\n');
        }
        members.push_str(" */\n");
    }
    members.push_str(name);
    if optional {
        members.push_str("?: ");
        members.push_str(&T::omittable());
    } else {
        members.push_str(": ");
        members.push_str(&T::reference());
    }
    members.push_str(", ");
    Ok(())
}

/// `type Name = { members };`
pub(crate) fn object<T: Object>(name: &str) -> Result<String, String> {
    Ok(format!("type {name} = {{ {}}};", T::members()?))
}

/// `type Name = "a" | "b";`
pub(crate) fn keywords(name: &str, keywords: &[&str]) -> String {
    let keywords: Vec<String> = keywords
        .iter()
        .map(|keyword| format!("\"{keyword}\""))
        .collect();
    format!("type {name} = {};", keywords.join(" | "))
}

/// The type of the payload of a tuple variant, from its constructor.
pub(crate) fn payload<E, T: TypeScript>(_constructor: fn(T) -> E) -> String {
    T::reference()
}

/// Declares an enum that the engine reads by hand as the union of its
/// variants, in order. A variant is its payload, its payload tagged with a
/// key (`{ "t": "view" } & ViewNode`), or the members of a wire struct
/// with the tag in front (`{ "type": "text", name: string, }`).
macro_rules! union_type {
    ($type:ident {
        $($variant:ident $(: $key:literal = $tag:literal $(=> $inline:ident)?)?),+ $(,)?
    }) => {
        impl $crate::typescript::TypeScript for $type {
            fn reference() -> String {
                stringify!($type).to_owned()
            }
        }

        impl $crate::typescript::Declaration for $type {
            fn declaration() -> Result<String, String> {
                // Every variant needs a declaration.
                const _: fn(&$type) = |value| match value {
                    $($type::$variant { .. })|+ => {}
                };
                let variants: Vec<String> = vec![$(
                    $crate::typescript::union_type!(
                        @variant $type, $variant $(: $key = $tag $(=> $inline)?)?
                    )
                ),+];
                Ok(format!("type {} = {};", stringify!($type), variants.join(" | ")))
            }
        }
    };
    (@variant $type:ident, $variant:ident) => {
        $crate::typescript::payload($type::$variant)
    };
    (@variant $type:ident, $variant:ident : $key:literal = $tag:literal) => {
        format!(
            "{{ \"{}\": \"{}\" }} & {}",
            $key,
            $tag,
            $crate::typescript::payload($type::$variant),
        )
    };
    (@variant $type:ident, $variant:ident : $key:literal = $tag:literal => $inline:ident) => {
        format!(
            "{{ \"{}\": \"{}\", {}}}",
            $key,
            $tag,
            <$inline as $crate::typescript::Object>::members()?,
        )
    };
}

pub(crate) use union_type;

/// The IR sources, for the doc comments of their fields.
const SOURCES: [&str; 12] = [
    include_str!("ir.rs"),
    include_str!("ir/fields.rs"),
    include_str!("ir/form.rs"),
    include_str!("ir/hyphenation.rs"),
    include_str!("ir/note.rs"),
    include_str!("ir/standard.rs"),
    include_str!("ir/style.rs"),
    include_str!("ir/table.rs"),
    include_str!("ir/tagged.rs"),
    include_str!("ir/template.rs"),
    include_str!("ir/view.rs"),
    include_str!("ir/xmp.rs"),
];

/// The doc comment lines of a struct field as rustdoc reads them: the text
/// after each `///`. The sources are formatted by rustfmt, so a struct starts
/// on a line `… struct Name {` and ends on a line `}`, and its fields, their
/// docs and their attributes are indented by four spaces.
fn field_docs(object: &str, field: &str) -> Result<Vec<&'static str>, String> {
    let header = format!("struct {object} {{");
    let mut lines = SOURCES.iter().flat_map(|source| source.lines());
    if !lines
        .by_ref()
        .any(|line| line == header || (line.starts_with("pub") && line.ends_with(&header)))
    {
        return Err(format!("struct {object} is not in the IR sources"));
    }

    let mut docs = Vec::new();
    let mut attribute_depth = 0_usize;
    for line in lines.take_while(|&line| line != "}") {
        if attribute_depth > 0 {
            attribute_depth = bracket_depth(attribute_depth, line);
            continue;
        }
        // Skip blank lines and the continuation lines of long field types.
        let Some(member) = line.strip_prefix("    ") else {
            continue;
        };
        if member.starts_with(' ') {
            continue;
        }
        if let Some(doc) = member.strip_prefix("///") {
            docs.push(doc);
        } else if member.starts_with("#[") {
            attribute_depth = bracket_depth(0, member);
        } else if !member.starts_with("//") {
            if field_name(member) == field {
                return Ok(docs);
            }
            docs.clear();
        }
    }
    Err(format!("{object}.{field} is not a field in the IR sources"))
}

fn bracket_depth(depth: usize, line: &str) -> usize {
    line.chars().fold(depth, |depth, char| match char {
        '[' => depth + 1,
        ']' => depth.saturating_sub(1),
        _ => depth,
    })
}

/// The name in a field line such as `pub(crate) name: Type,`.
fn field_name(line: &str) -> &str {
    let line = match line.strip_prefix("pub(") {
        Some(rest) => rest.split_once(") ").map_or(rest, |(_, rest)| rest),
        None => line.strip_prefix("pub ").unwrap_or(line),
    };
    line.split_once(':').map_or(line, |(name, _)| name)
}
