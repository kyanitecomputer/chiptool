use std::collections::BTreeSet;

use anyhow::Result;

use super::comment;
use super::names::{unique, Names};
use crate::ir::*;

/// Render the base addresses and interrupt numbers of a device.
pub fn render(device: &Device, names: &Names) -> Result<String> {
    let bases = device.peripherals.iter().map(|p| {
        (
            &p.name,
            &p.description,
            "Base",
            format!("{:#x}", p.base_address),
        )
    });
    let irqs = device
        .interrupts
        .iter()
        .map(|i| (&i.name, &i.description, "IRQ", i.value.to_string()));
    Ok(group("Base addresses.", bases, names)? + &group("Interrupt numbers.", irqs, names)?)
}

fn group<'a>(
    title: &str,
    items: impl Iterator<Item = (&'a String, &'a Option<String>, &'static str, String)>,
    names: &Names,
) -> Result<String> {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for (name, description, suffix, value) in items {
        let ident = names.word(name) + suffix;
        unique(&mut seen, &ident, "the device")?;
        out += &comment(description.as_deref().unwrap_or(name), "\t");
        out += &format!("\t{ident} = {value}\n");
    }
    Ok(if out.is_empty() {
        out
    } else {
        format!("\n// {title}\nconst (\n{out})\n")
    })
}
