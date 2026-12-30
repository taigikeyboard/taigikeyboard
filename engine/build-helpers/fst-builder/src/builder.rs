//! Build subcommand: read stdin `TL\tkey\trowid` (and `SH_FROM_TL\ttl_num\trowid`)
//! lines, emit byte-sorted fst.
//!
//! Wire format (mirrors `docs/engine/binary-format.md` § dictionary.fst):
//!   key_bytes (UTF-8) || 0xFF || rowid_le_4
//!
//! `0xFF` separates key from rowid because UTF-8 byte classes never produce
//! `0xFF` mid-sequence. Multiple rowids per key appear as multiple entries.

use std::fs::File;
use std::io::{self, BufRead, BufWriter};

const SEPARATOR: u8 = 0xFF;

// Stats returned to `main`, which prints them as a log line.
pub struct BuildStats {
    pub entries: usize,
    pub distinct_keys: usize,
}

fn push_entry(
    key: &str,
    rowid: u32,
    line_no: usize,
    entries: &mut Vec<Vec<u8>>,
    distinct_keys: &mut std::collections::HashSet<String>,
) -> Result<(), String> {
    let key_bytes = key.as_bytes();
    if key_bytes.contains(&SEPARATOR) {
        return Err(format!(
            "line {}: key `{}` contains 0xFF separator byte",
            line_no, key
        ));
    }
    distinct_keys.insert(key.to_string());

    let mut entry = Vec::with_capacity(key_bytes.len() + 1 + 4);
    entry.extend_from_slice(key_bytes);
    entry.push(SEPARATOR);
    entry.extend_from_slice(&rowid.to_le_bytes());
    entries.push(entry);
    Ok(())
}

fn collect_entries<R: BufRead>(reader: R) -> Result<(Vec<Vec<u8>>, usize), String> {
    let mut entries: Vec<Vec<u8>> = Vec::new();
    let mut distinct_keys = std::collections::HashSet::new();
    let mut line_no: usize = 0;
    let mut sh_lines_in: usize = 0;
    let mut sh_entries_out: usize = 0;
    let mut sh_skipped: usize = 0;

    for line_res in reader.lines() {
        line_no += 1;
        let line = line_res.map_err(|e| format!("line {}: read error: {}", line_no, e))?;
        if line.is_empty() {
            continue;
        }
        let mut fields = line.split('\t');
        let marker = fields
            .next()
            .ok_or_else(|| format!("line {}: missing marker field", line_no))?;
        let key = fields
            .next()
            .ok_or_else(|| format!("line {}: missing key field", line_no))?;
        let rowid_str = fields
            .next()
            .ok_or_else(|| format!("line {}: missing rowid field", line_no))?;
        if fields.next().is_some() {
            return Err(format!("line {}: too many fields", line_no));
        }
        let rowid: u32 = rowid_str
            .parse()
            .map_err(|e| format!("line {}: rowid `{}` parse error: {}", line_no, rowid_str, e))?;

        match marker {
            "TL" => {
                push_entry(key, rowid, line_no, &mut entries, &mut distinct_keys)?;
            }
            "SH_FROM_TL" => {
                sh_lines_in += 1;
                if let Some(variants) = phonetics::encode_tl_num_line_variants(key) {
                    for (sh_num, sh_notone) in variants {
                        push_entry(
                            &format!("sh:{sh_num}"),
                            rowid,
                            line_no,
                            &mut entries,
                            &mut distinct_keys,
                        )?;
                        sh_entries_out += 1;
                        if !sh_notone.is_empty() {
                            push_entry(
                                &format!("sh:{sh_notone}"),
                                rowid,
                                line_no,
                                &mut entries,
                                &mut distinct_keys,
                            )?;
                            sh_entries_out += 1;
                        }
                    }
                } else {
                    sh_skipped += 1;
                }
            }
            other => {
                return Err(format!(
                    "line {}: unsupported marker `{}` (expected `TL` or `SH_FROM_TL`)",
                    line_no, other
                ));
            }
        }
    }

    if sh_skipped > 0 {
        eprintln!("[fst-builder] SH_FROM_TL unencodable rows skipped: {sh_skipped}");
    }
    if sh_lines_in > 0 && sh_entries_out == 0 {
        return Err(
            "SH_FROM_TL: zero sh: entries emitted from non-empty input — check shorthand encoder"
                .to_string(),
        );
    }
    if entries.is_empty() {
        return Err("no input pairs received on stdin".to_string());
    }

    entries.sort_unstable();
    entries.dedup();
    Ok((entries, distinct_keys.len()))
}

pub(crate) fn run_build(output_path: &str) -> Result<BuildStats, String> {
    let stdin = io::stdin();
    let (entries, distinct_keys) = collect_entries(stdin.lock())?;

    let file =
        File::create(output_path).map_err(|e| format!("create output `{}`: {}", output_path, e))?;
    let writer = BufWriter::new(file);
    let mut builder =
        fst::SetBuilder::new(writer).map_err(|e| format!("fst SetBuilder init: {}", e))?;

    for entry in &entries {
        builder
            .insert(entry)
            .map_err(|e| format!("fst insert: {}", e))?;
    }

    builder.finish().map_err(|e| format!("fst finish: {}", e))?;

    Ok(BuildStats {
        entries: entries.len(),
        distinct_keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sh_from_tl_emits_num_and_notone_and_dedups() {
        let input = "\
TL\ttl:tai5gi2\t1
SH_FROM_TL\ttai5gi2\t1
SH_FROM_TL\ttai5gi2\t1
SH_FROM_TL\tinvalid\t2
";
        let (entries, distinct_keys) = collect_entries(input.as_bytes()).expect("collect");
        let keys: Vec<String> = entries
            .iter()
            .map(|e| {
                let sep = e.iter().position(|&b| b == SEPARATOR).unwrap();
                std::str::from_utf8(&e[..sep]).unwrap().to_string()
            })
            .collect();
        assert_eq!(keys, vec!["sh:tj5gi2", "sh:tjgi", "tl:tai5gi2"]);
        assert_eq!(distinct_keys, 3);
    }

    #[test]
    fn sh_from_tl_fails_loud_when_all_rows_unencodable() {
        let err = collect_entries("SH_FROM_TL\tbad\t1\n".as_bytes()).expect_err("must fail");
        assert!(err.contains("zero sh: entries emitted"));
    }

    #[test]
    fn sh_from_tl_emits_nnh_lh_and_l_variants() {
        let input = "SH_FROM_TL\thonnh4\t1\n";
        let (entries, distinct_keys) = collect_entries(input.as_bytes()).expect("collect");
        let mut keys: Vec<String> = entries
            .iter()
            .map(|e| {
                let sep = e.iter().position(|&b| b == SEPARATOR).unwrap();
                std::str::from_utf8(&e[..sep]).unwrap().to_string()
            })
            .collect();
        keys.sort();
        assert_eq!(keys, vec!["sh:hol", "sh:hol4", "sh:holh", "sh:holh4"]);
        assert_eq!(distinct_keys, 4);
    }

    #[test]
    fn sh_from_tl_emits_diphthong_coda_and_medial_packed_variants() {
        let input = "SH_FROM_TL\ttai5uan5\t1\n";
        let (entries, distinct_keys) = collect_entries(input.as_bytes()).expect("collect");
        let mut keys: Vec<String> = entries
            .iter()
            .map(|e| {
                let sep = e.iter().position(|&b| b == SEPARATOR).unwrap();
                std::str::from_utf8(&e[..sep]).unwrap().to_string()
            })
            .collect();
        keys.sort();
        assert_eq!(
            keys,
            vec!["sh:tj5wud5", "sh:tj5wzn5", "sh:tjwud", "sh:tjwzn"]
        );
        assert_eq!(distinct_keys, 4);
    }
}
