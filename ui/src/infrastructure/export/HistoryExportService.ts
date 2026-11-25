/**
 * @file HistoryExportService.ts
 * @brief Multi-format export service (Markdown, CSV, JSON) for Yap transcription history.
 *
 * Provides utilities to export historical voice dictation transcripts into:
 * - Markdown (.md): Formatted with headers, metadata tables, raw vs. polished diffs, and latency profiles.
 * - CSV (.csv): RFC 4180 compliant comma-separated values with quotation escaping.
 * - JSON (.json): Structured, schema-compatible JSON data for backup, analysis, and fine-tuning.
 */

import { TranscriptionHistoryItem } from '../../core/entities/transcription';

export class HistoryExportService {
  /**
   * Serializes a list of transcription history items into human-readable GitHub-flavored Markdown.
   *
   * @param items Historical transcription items to export.
   * @returns Formatted Markdown string.
   */
  public static exportToMarkdown(items: TranscriptionHistoryItem[]): string {
    const lines: string[] = [];
    const generatedDate = new Date().toISOString();

    lines.push('# Yap Voice Dictation - Transcription History');
    lines.push(`*Generated on: ${generatedDate}* | *Total Records: ${items.length}*\n`);

    if (items.length === 0) {
      lines.push('_No transcription records available to export._\n');
      return lines.join('\n');
    }

    lines.push('---');
    lines.push('## Summary Metrics\n');
    const totalWords = items.reduce((acc, it) => acc + (it.polishedText ? it.polishedText.split(/\s+/).filter(Boolean).length : 0), 0);
    const avgLatency = items.length > 0
      ? (items.reduce((acc, it) => acc + (it.latency?.totalMs ?? 0), 0) / items.length).toFixed(1)
      : '0.0';

    lines.push(`- **Total Utterances:** ${items.length}`);
    lines.push(`- **Total Words Transcribed:** ${totalWords}`);
    lines.push(`- **Average End-to-End Latency:** ${avgLatency} ms\n`);
    lines.push('---\n');

    lines.push('## Transcripts Feed\n');

    for (const [index, item] of items.entries()) {
      const dateStr = new Date(item.timestamp).toLocaleString();
      const starredMark = item.starred ? ' ⭐' : '';
      const modeStr = item.mode || 'AUTO_POLISH';
      const appStr = item.targetApp || 'Active Window';

      lines.push(`### ${index + 1}. [${item.id}] ${starredMark}`);
      lines.push(`- **Timestamp:** ${dateStr} (${item.timestamp})`);
      lines.push(`- **Target Application:** \`${appStr}\``);
      lines.push(`- **Processing Mode:** \`${modeStr}\``);

      if (item.latency) {
        lines.push(
          `- **Latency Breakdown:** Total: **${item.latency.totalMs ?? 0}ms** (Audio: ${item.latency.audioMs ?? 0}ms | STT: ${item.latency.sttMs ?? 0}ms | Norm: ${item.latency.normalizationMs ?? 0}ms | Inject: ${item.latency.injectionMs ?? 0}ms)`
        );
      }

      lines.push('\n**Polished Output:**');
      lines.push('```text');
      lines.push(item.polishedText || '');
      lines.push('```\n');

      lines.push('**Raw STT Transcript:**');
      lines.push(`> ${item.rawTranscript ? item.rawTranscript.replace(/\n/g, '\n> ') : '_None_'}\n`);
      lines.push('---\n');
    }

    return lines.join('\n');
  }

  /**
   * Serializes transcription history items into RFC 4180 compliant CSV format.
   *
   * @param items Historical transcription items to export.
   * @returns Formatted CSV string.
   */
  public static exportToCSV(items: TranscriptionHistoryItem[]): string {
    const headers = [
      'id',
      'timestamp',
      'iso_datetime',
      'target_app',
      'mode',
      'starred',
      'word_count',
      'audio_ms',
      'stt_ms',
      'norm_ms',
      'inject_ms',
      'total_ms',
      'polished_text',
      'raw_transcript',
    ];

    const rows: string[] = [headers.join(',')];

    for (const item of items) {
      const isoDate = new Date(item.timestamp).toISOString();
      const words = item.polishedText ? item.polishedText.split(/\s+/).filter(Boolean).length : 0;
      const audioMs = item.latency?.audioMs ?? 0;
      const sttMs = item.latency?.sttMs ?? 0;
      const normMs = item.latency?.normalizationMs ?? 0;
      const injectMs = item.latency?.injectionMs ?? 0;
      const totalMs = item.latency?.totalMs ?? 0;

      const row = [
        SelfEscape(item.id),
        item.timestamp.toString(),
        SelfEscape(isoDate),
        SelfEscape(item.targetApp || ''),
        SelfEscape(item.mode || ''),
        item.starred ? 'true' : 'false',
        words.toString(),
        audioMs.toString(),
        sttMs.toString(),
        normMs.toString(),
        injectMs.toString(),
        totalMs.toString(),
        SelfEscape(item.polishedText || ''),
        SelfEscape(item.rawTranscript || ''),
      ];

      rows.push(row.join(','));
    }

    return rows.join('\r\n');
  }

  /**
   * Serializes transcription history items into standardized JSON.
   *
   * @param items Historical transcription items to export.
   * @param pretty Whether to format JSON with 2-space indentation.
   * @returns Formatted JSON string.
   */
  public static exportToJSON(items: TranscriptionHistoryItem[], pretty: boolean = true): string {
    return JSON.stringify(items, null, pretty ? 2 : 0);
  }

  /**
   * Triggers a browser/client download for the designated content string.
   *
   * @param content Serialized file content string.
   * @param filename Target file name (e.g. "yap-history-2026.md").
   * @param mimeType MIME type header (e.g. "text/markdown;charset=utf-8").
   */
  public static downloadFile(content: string, filename: string, mimeType: string): void {
    if (typeof window === 'undefined' || typeof document === 'undefined') {
      return;
    }

    const blob = new Blob([content], { type: mimeType });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    URL.revokeObjectURL(url);
  }
}

/**
 * Escapes CSV field text per RFC 4180 rules.
 */
function SelfEscape(value: string): string {
  if (value.includes(',') || value.includes('"') || value.includes('\n') || value.includes('\r')) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}
