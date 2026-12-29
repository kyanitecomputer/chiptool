use std::collections::BTreeSet;

use anyhow::Result;

use super::names::{unique, Kind, Names};
use super::{comment, describe, uint};
use crate::ir::*;

/// Render an enum as a type with one constant per value.
pub fn render(e: &Enum, path: &str, names: &Names) -> Result<String> {
    let ty = names.get(Kind::Enum, path)?;
    let mut out = comment(&describe(ty, e.description.as_deref()), "");
    out += &format!("type {ty} {}\n\nconst (\n", uint(e.bit_size)?);
    let mut seen = BTreeSet::new();
    let consts: Vec<(String, u64, Option<&str>)> = e
        .variants
        .iter()
        .map(|v| {
            (
                format!("{ty}{}", names.word(&v.name)),
                v.value,
                v.description.as_deref(),
            )
        })
        .collect();
    for (i, (name, value, description)) in consts.iter().enumerate() {
        unique(&mut seen, name, path)?;
        if let Some(d) = description {
            out += &comment(d, "\t");
        }
        // gofmt aligns neighbours without a comment between them.
        let start = (0..=i).rev().find(|&j| consts[j].2.is_some()).unwrap_or(0);
        let end = (i + 1..consts.len())
            .find(|&j| consts[j].2.is_some())
            .unwrap_or(consts.len());
        let width = consts[start..end]
            .iter()
            .map(|c| c.0.len())
            .max()
            .unwrap_or(0);
        out += &format!("\t{name:width$} {ty} = {value}\n");
    }
    out += ")\n";
    Ok(out)
}
