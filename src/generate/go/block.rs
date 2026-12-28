use std::collections::BTreeSet;

use anyhow::{bail, Result};

use super::names::{unique, Kind, Names};
use super::{comment, describe, func};
use crate::ir::*;

/// Render a block as a struct with accessors for registers and inner blocks.
pub fn render(block: &Block, path: &str, names: &Names) -> Result<String> {
    let ty = names.get(Kind::Block, path)?;
    let mut out = comment(&describe(ty, block.description.as_deref()), "");
    out += &format!("type {ty} struct {{\n\tBase uintptr\n}}\n");

    let mut items: Vec<&BlockItem> = block.items.iter().collect();
    items.sort_by_key(|i| (i.byte_offset, &i.name));
    let mut seen = BTreeSet::new();
    for item in items {
        let name = names.word(&item.name);
        unique(&mut seen, &name, path)?;
        out += &match &item.inner {
            BlockItemInner::Register(r) => register(item, r, ty, &name, names)?,
            BlockItemInner::Block(b) => inner(item, names.get(Kind::Block, &b.block)?, ty, &name),
        };
    }
    Ok(out)
}

fn register(
    item: &BlockItem,
    reg: &Register,
    ty: &str,
    name: &str,
    names: &Names,
) -> Result<String> {
    let bits = reg.bit_size;
    if !matches!(bits, 8 | 16 | 32 | 64) {
        bail!("{ty}.{name}: no access with {bits} bits");
    }
    let raw = format!("uint{bits}");
    let value = match &reg.fieldset {
        Some(fs) => names.get(Kind::FieldSet, fs)?.to_string(),
        None => raw.clone(),
    };
    let array = item.array.as_ref();
    let (index, count) = match array {
        Some(a) => ("n int", format!(" n, 0 to {}", len(a).saturating_sub(1))),
        None => ("", String::new()),
    };
    // reg.Read64 takes the address as uint64.
    let wide = |a: String| {
        if bits == 64 {
            format!("uint64({a})")
        } else {
            a
        }
    };

    let mut out = String::new();
    if !matches!(reg.access, Access::Write) {
        let addr = wide(address(item.byte_offset, array, true));
        let read = format!("reg.Read{bits}({addr})");
        let read = if value == raw {
            read
        } else {
            format!("{value}({read})")
        };
        let intro = format!("Read{name} reads {}{count}", item.name);
        out += &format!(
            "\n{}",
            comment(&describe(&intro, item.description.as_deref()), "")
        );
        out += &func(
            &format!("(p {ty}) Read{name}({index}) {value}"),
            &format!("return {read}"),
        );
    }
    if !matches!(reg.access, Access::Read) {
        let addr = wide(address(item.byte_offset, array, bits == 64));
        let v = if value == raw {
            "v".to_string()
        } else {
            format!("{raw}(v)")
        };
        let intro = format!("Write{name} writes {}{count}", item.name);
        // The reading method has the description already.
        let text = item
            .description
            .as_deref()
            .filter(|_| matches!(reg.access, Access::Write));
        let comma = if index.is_empty() { "" } else { ", " };
        out += &format!("\n{}", comment(&describe(&intro, text), ""));
        out += &func(
            &format!("(p {ty}) Write{name}({index}{comma}v {value})"),
            &format!("reg.Write{bits}({addr}, {v})"),
        );
    }
    Ok(out)
}

fn inner(item: &BlockItem, inner: &str, ty: &str, name: &str) -> String {
    let (index, count) = match &item.array {
        Some(a) => ("n int", format!(" n, 0 to {}", len(a).saturating_sub(1))),
        None => ("", String::new()),
    };
    let addr = address(item.byte_offset, item.array.as_ref(), true);
    let intro = format!("{name} returns {}{count}", item.name);
    let get = func(
        &format!("(p {ty}) {name}({index}) {inner}"),
        &format!("return {inner}{{{addr}}}"),
    );
    format!(
        "\n{}{get}",
        comment(&describe(&intro, item.description.as_deref()), "")
    )
}

fn len(array: &Array) -> usize {
    match array {
        Array::Regular(a) => a.len as usize,
        Array::Cursed(a) => a.offsets.len(),
    }
}

/// Address of an item. gofmt puts spaces around the + only when the sum is the
/// one argument of a call.
fn address(offset: u32, array: Option<&Array>, alone: bool) -> String {
    let mut terms = vec!["p.Base".to_string()];
    if offset != 0 {
        terms.push(format!("{offset:#x}"));
    }
    match array {
        Some(Array::Regular(a)) => terms.push(format!("index(n, {})*{:#x}", a.len, a.stride)),
        Some(Array::Cursed(a)) => {
            let offsets: Vec<String> = a.offsets.iter().map(|o| format!("{o:#x}")).collect();
            terms.push(format!("[...]uintptr{{{}}}[n]", offsets.join(", ")));
        }
        None => {}
    }
    terms.join(if alone { " + " } else { "+" })
}
