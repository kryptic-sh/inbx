# Log redaction, retention and JSON output

2026-04-26

- **No redaction layer.** Authorization headers, OAuth tokens and message bodies
  stay out of the logs only because no call site logs them. A filter would be
  the safer design.
- **No retention.** The daily log files accumulate.
- **No JSON output;** both sinks use the text formatter.
