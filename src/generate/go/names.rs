use std::collections::{BTreeMap, BTreeSet};

use anyhow::{bail, Context, Result};

use super::{module, GoOptions};
use crate::ir::IR;

/// Words that Go code writes in upper case.
const INITIALISMS: &[&str] = &[
    "AHB", "APB", "API", "ASCII", "BMC", "CPU", "CRC", "DDR", "DMA", "DRAM", "ECC", "FIFO", "GIC",
    "GPIO", "I2C", "I3C", "ID", "IO", "IP", "IRQ", "JTAG", "LPC", "MAC", "MDIO", "MII", "PCI",
    "PCIE", "PHY", "PLL", "PWM", "RAM", "ROM", "RX", "SD", "SPI", "SRAM", "TCP", "TX", "UART",
    "UDP", "USB", "VGA",
];

/// The Go names of all types of a package.
pub struct Names<'a> {
    opts: &'a GoOptions,
    types: BTreeMap<(Kind, String), String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Block,
    FieldSet,
    Enum,
}

/// What stands in front of the name of a type.
#[derive(Clone, Copy)]
enum Prefix {
    None,
    Peripheral,
    Module,
}

/// First word of the module, `uart` of `uart_v1::LCR`.
fn peripheral(path: &str) -> &str {
    module(path).split('_').next().unwrap_or_default()
}

impl<'a> Names<'a> {
    /// Name all types. Where a name appears twice, its owner keeps it and the
    /// others get their module in front.
    pub fn new(
        opts: &'a GoOptions,
        ir: &IR,
        fieldsets: &BTreeSet<&String>,
        enums: &BTreeSet<&String>,
    ) -> Result<Self> {
        let mut names = Names {
            opts,
            types: BTreeMap::new(),
        };
        let types: Vec<(Kind, &String)> = (ir.blocks.keys().map(|p| (Kind::Block, p)))
            .chain(fieldsets.iter().map(|p| (Kind::FieldSet, *p)))
            .chain(enums.iter().map(|p| (Kind::Enum, *p)))
            .collect();
        // Names of enums are general, so they always carry the peripheral.
        let mut prefix: Vec<Prefix> = types
            .iter()
            .map(|(k, _)| {
                if *k == Kind::Enum {
                    Prefix::Peripheral
                } else {
                    Prefix::None
                }
            })
            .collect();
        loop {
            let mut users: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for (i, (_, path)) in types.iter().enumerate() {
                users
                    .entry(names.candidate(path, prefix[i]))
                    .or_default()
                    .push(i);
            }
            let mut done = true;
            for (name, mut users) in users.into_iter().filter(|(_, u)| u.len() > 1) {
                let owns = |i: usize| {
                    name.to_lowercase()
                        .starts_with(&peripheral(types[i].1).to_lowercase())
                };
                users.sort_by_key(|&i| (types[i].0, !owns(i)));
                let keeps = types[users[0]].0 == Kind::Block || owns(users[0]);
                for &i in &users[usize::from(keeps)..] {
                    prefix[i] = match prefix[i] {
                        Prefix::None => Prefix::Peripheral,
                        Prefix::Peripheral => Prefix::Module,
                        Prefix::Module => {
                            bail!("two types are called {name}, one of them is {}", types[i].1)
                        }
                    };
                    done = false;
                }
            }
            if done {
                break;
            }
        }
        for ((kind, path), prefix) in types.into_iter().zip(prefix) {
            names
                .types
                .insert((kind, path.clone()), names.candidate(path, prefix));
        }
        Ok(names)
    }

    fn candidate(&self, path: &str, prefix: Prefix) -> String {
        let name = path.rsplit("::").next().unwrap_or(path);
        let owner = peripheral(path);
        match prefix {
            Prefix::Module => self.word(path),
            Prefix::Peripheral if !name.to_lowercase().starts_with(&owner.to_lowercase()) => {
                self.word(&format!("{owner}_{name}"))
            }
            _ => self.word(name),
        }
    }

    pub fn get(&self, kind: Kind, path: &str) -> Result<&str> {
        self.types
            .get(&(kind, path.to_string()))
            .map(String::as_str)
            .with_context(|| format!("{path} is used but not defined"))
    }

    /// Turn SNAKE_CASE into MixedCaps.
    pub fn word(&self, name: &str) -> String {
        let mut out = String::new();
        for word in name.split(['_', ':']).filter(|w| !w.is_empty()) {
            // CH1_0 and CH10 have to stay different.
            if out.ends_with(|c: char| c.is_ascii_digit())
                && word.starts_with(|c: char| c.is_ascii_digit())
            {
                out.push('_');
            }
            let upper = word.to_uppercase();
            let stem = upper.trim_end_matches(|c: char| c.is_ascii_digit());
            let known = |w: &str| INITIALISMS.contains(&w) || self.opts.initialisms.contains(w);
            if known(&upper) || known(stem) {
                out.push_str(&upper);
            } else if word.chars().any(|c| c.is_ascii_lowercase())
                && word.chars().any(|c| c.is_ascii_uppercase())
            {
                out.push_str(&upper[..1]);
                out.push_str(&word[1..]);
            } else {
                out.push_str(&upper[..1]);
                out.push_str(&word[1..].to_lowercase());
            }
        }
        if out.starts_with(|c: char| c.is_ascii_digit()) {
            out.insert(0, 'N');
        }
        out
    }
}

/// Fails when a name appears a second time in `owner`.
pub fn unique(seen: &mut BTreeSet<String>, name: &str, owner: &str) -> Result<()> {
    if !seen.insert(name.to_string()) {
        bail!("{owner} has two items called {name}");
    }
    Ok(())
}
