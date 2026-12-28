use std::collections::BTreeSet;

use anyhow::{bail, Result};

use super::names::{unique, Kind, Names};
use super::{comment, describe, func, uint};
use crate::ir::*;

/// Render a fieldset as an integer type with methods for its fields.
pub fn render(fs: &FieldSet, path: &str, names: &Names) -> Result<String> {
    let ty = names.get(Kind::FieldSet, path)?;
    let mut out = comment(&describe(ty, fs.description.as_deref()), "");
    out += &format!("type {ty} {}\n", uint(fs.bit_size)?);
    let mut seen = BTreeSet::new();
    for f in &fs.fields {
        let name = names.word(&f.name);
        unique(&mut seen, &name, path)?;
        out += &field(f, ty, &name, fs.bit_size, names)?;
    }
    Ok(out)
}

fn field(f: &Field, ty: &str, name: &str, width: u32, names: &Names) -> Result<String> {
    let BitOffset::Regular(offset) = f.bit_offset else {
        bail!("{ty}.{name}: fields in several pieces are not supported");
    };
    let value = match &f.enumm {
        Some(e) => names.get(Kind::Enum, e)?,
        None if f.bit_size == 1 => "bool",
        None => uint(f.bit_size)?,
    };
    // Where the field starts, for one of several fields as an expression of n.
    let (index, shift) = match &f.array {
        None => ("", offset.to_string()),
        Some(Array::Regular(a)) => {
            let n = format!("index(n, {})", a.len);
            let step = if a.stride == 1 {
                n
            } else {
                format!("{n}*{}", a.stride)
            };
            let shift = match (offset, a.stride) {
                (0, 1) => step,
                (0, _) => format!("({step})"),
                (_, 1) => format!("({offset} + n)"),
                _ => format!("({offset} + {step})"),
            };
            ("n int", shift)
        }
        Some(Array::Cursed(a)) => {
            let offsets: Vec<String> = a.offsets.iter().map(|o| (o + offset).to_string()).collect();
            ("n int", format!("[...]uint{{{}}}[n]", offsets.join(", ")))
        }
    };
    let comma = if index.is_empty() { "" } else { ", " };
    let mask = if f.bit_size == 64 {
        u64::MAX
    } else {
        (1 << f.bit_size) - 1
    };

    let doc = match f.description.as_deref().map(str::trim) {
        Some(d) if d.starts_with("Bit") => format!("{name} returns b{}", &d[1..]),
        d => describe(&format!("{name} returns {}", f.name), d),
    };
    let mut out = format!("\n{}", comment(&doc, ""));
    let getter = format!("(v {ty}) {name}({index}) {value}");
    let setter = |arg: &str| format!("(v {ty}) With{name}({index}{comma}{arg} {value}) {ty}");
    let set_doc = format!("\n// With{name} returns v with another {name}.\n");
    if value == "bool" {
        let bit = if shift == "0" {
            "1".to_string()
        } else {
            format!("(1<<{shift})")
        };
        let clear = if shift == "0" {
            "1".to_string()
        } else {
            format!("(1 << {shift})")
        };
        let or = if shift == "0" {
            "1".to_string()
        } else {
            format!("1<<{shift}")
        };
        out += &func(&getter, &format!("return v&{bit} != 0"));
        out += &set_doc;
        out += &format!(
            "func {} {{\n\tif on {{\n\t\treturn v | {or}\n\t}}\n\treturn v &^ {clear}\n}}\n",
            setter("on")
        );
    } else if f.bit_size == width {
        out += &func(&getter, &format!("return {value}(v)"));
        out += &set_doc;
        out += &func(&setter("x"), &format!("return {ty}(x)"));
    } else {
        let (get, clear, put) = if shift == "0" {
            (
                format!("v & {mask:#x}"),
                format!("{mask:#x}"),
                format!("{ty}(x)&{mask:#x}"),
            )
        } else {
            (
                format!("v >> {shift} & {mask:#x}"),
                format!("({mask:#x}<<{shift})"),
                format!("{ty}(x)&{mask:#x}<<{shift}"),
            )
        };
        out += &func(&getter, &format!("return {value}({get})"));
        out += &set_doc;
        out += &func(&setter("x"), &format!("return v&^{clear} | {put}"));
    }
    Ok(out)
}
