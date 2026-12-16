use std::path::Path;

use crate::db::models::ParserProfile;
use crate::parsers::csv_parser::{parse_csv, CsvProfileConfig};
use crate::parsers::filename::parse_filename_hints;
use crate::parsers::ofx_parser::parse_ofx;
use crate::parsers::pdf::{extract_pdf_layout_text, parse_pdf_text};
use crate::parsers::ParsedDocument;

pub struct DetectionOutput {
    pub parsed: ParsedDocument,
    pub extracted_text: Option<String>,
}

/// Detect file format from magic bytes + extension and invoke the appropriate deterministic parser,
/// enriching with descriptive filename metadata hints as secondary context & fallback.
pub fn parse_file_deterministic(
    path: &Path,
    original_filename: &str,
    custom_profiles: &[ParserProfile],
    explicit_csv: Option<(&str, CsvProfileConfig)>,
    forced_pdf_kind: Option<&str>,
) -> anyhow::Result<DetectionOutput> {
    let bytes = std::fs::read(path)?;
    let lower_name = original_filename.to_lowercase();
    let hints = parse_filename_hints(original_filename);

    let is_pdf = bytes.starts_with(b"%PDF") || lower_name.ends_with(".pdf");
    if is_pdf {
        let text = extract_pdf_layout_text(path)?;
        let mut parsed = parse_pdf_text(&text, original_filename, custom_profiles, forced_pdf_kind);
        parsed.apply_filename_hints(&hints);
        if let Some(fk) = forced_pdf_kind {
            parsed.document_kind = fk.to_string();
        }
        return Ok(DetectionOutput {
            parsed,
            extracted_text: Some(text),
        });
    }

    let text = String::from_utf8_lossy(&bytes).to_string();
    let head_upper = text.chars().take(512).collect::<String>().to_uppercase();

    let is_ofx = lower_name.ends_with(".ofx")
        || lower_name.ends_with(".qfx")
        || head_upper.contains("OFXHEADER")
        || head_upper.contains("<OFX>");
    if is_ofx {
        let mut parsed = parse_ofx(&text);
        parsed.apply_filename_hints(&hints);
        return Ok(DetectionOutput {
            parsed,
            extracted_text: Some(text),
        });
    }

    let is_csv = lower_name.ends_with(".csv") || explicit_csv.is_some();
    if is_csv {
        let mut parsed = parse_csv(&text, custom_profiles, explicit_csv);
        parsed.apply_filename_hints(&hints);
        return Ok(DetectionOutput {
            parsed,
            extracted_text: Some(text),
        });
    }

    // Fallback for plain text statements/paystubs/bills (.txt)
    let mut parsed = parse_pdf_text(&text, original_filename, custom_profiles, forced_pdf_kind);
    parsed.apply_filename_hints(&hints);
    if let Some(fk) = forced_pdf_kind {
        parsed.document_kind = fk.to_string();
    }
    Ok(DetectionOutput {
        parsed,
        extracted_text: Some(text),
    })
}
