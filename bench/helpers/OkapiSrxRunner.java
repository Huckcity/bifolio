import java.io.BufferedReader;
import java.io.FileInputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.sf.okapi.common.ISegmenter;
import net.sf.okapi.common.LocaleId;
import net.sf.okapi.common.Range;
import net.sf.okapi.lib.segmentation.SRXDocument;

/**
 * Headless Java oracle running Okapi Framework 1.48.0's official SRXDocument segmenter.
 * Invoked directly via Java 25 single-file source launch (no javac needed):
 *   java -cp 'bench/tools/okapi/lib/*' bench/helpers/OkapiSrxRunner.java <batch.tsv> [custom.srx]
 *
 * Input TSV (UTF-8): id \t locale \t escaped_text (\n, \r, \t escaped)
 * Output JSON to stdout:
 *   { "elapsed_ms": ..., "results": [ { "id": ..., "locale": ..., "segments": [ { "text": ..., "start_byte": ..., "end_byte": ... } ] } ] }
 */
public class OkapiSrxRunner {

    static class Item {
        final String id;
        final String locale;
        final String text;
        Item(String id, String locale, String text) {
            this.id = id;
            this.locale = locale;
            this.text = text;
        }
    }

    static String unescapeTsv(String s) {
        StringBuilder sb = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '\\' && i + 1 < s.length()) {
                char n = s.charAt(i + 1);
                if (n == 'n') { sb.append('\n'); i++; continue; }
                if (n == 'r') { sb.append('\r'); i++; continue; }
                if (n == 't') { sb.append('\t'); i++; continue; }
                if (n == '\\') { sb.append('\\'); i++; continue; }
            }
            sb.append(c);
        }
        return sb.toString();
    }

    static String jsonEscape(String s) {
        StringBuilder sb = new StringBuilder(s.length() + 16);
        sb.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"': sb.append("\\\""); break;
                case '\\': sb.append("\\\\"); break;
                case '\b': sb.append("\\b"); break;
                case '\f': sb.append("\\f"); break;
                case '\n': sb.append("\\n"); break;
                case '\r': sb.append("\\r"); break;
                case '\t': sb.append("\\t"); break;
                default:
                    if (c < 0x20) {
                        sb.append(String.format("\\u%04x", (int) c));
                    } else {
                        sb.append(c);
                    }
            }
        }
        sb.append('"');
        return sb.toString();
    }

    static int utf8Offset(String text, int charIdx) {
        if (charIdx <= 0) return 0;
        if (charIdx >= text.length()) return text.getBytes(StandardCharsets.UTF_8).length;
        return text.substring(0, charIdx).getBytes(StandardCharsets.UTF_8).length;
    }

    public static void main(String[] args) throws Exception {
        if (args.length < 1) {
            System.err.println("Usage: OkapiSrxRunner <batch.tsv> [srx_file]");
            System.exit(2);
        }

        List<Item> items = new ArrayList<>();
        try (BufferedReader br = new BufferedReader(
                new InputStreamReader(new FileInputStream(args[0]), StandardCharsets.UTF_8))) {
            String line;
            while ((line = br.readLine()) != null) {
                if (line.isEmpty()) continue;
                int t1 = line.indexOf('\t');
                int t2 = line.indexOf('\t', t1 + 1);
                if (t1 < 0 || t2 < 0) continue;
                String id = line.substring(0, t1);
                String locale = line.substring(t1 + 1, t2);
                String text = unescapeTsv(line.substring(t2 + 1));
                items.add(new Item(id, locale, text));
            }
        }

        SRXDocument doc = new SRXDocument();
        if (args.length >= 2 && !args[1].isEmpty()) {
            doc.loadRules(args[1]);
        } else {
            try (InputStream is = SRXDocument.class.getResourceAsStream(
                    "/net/sf/okapi/lib/segmentation/defaultSegmentation.srx")) {
                doc.loadRules(is);
            }
        }

        Map<String, ISegmenter> segmenters = new HashMap<>();
        for (Item item : items) {
            segmenters.computeIfAbsent(item.locale,
                    loc -> doc.compileLanguageRules(LocaleId.fromString(loc), null));
        }

        // Warmup pass (first 20 items) so JVM JIT does not artificially handicap Okapi
        int warm = Math.min(items.size(), 20);
        for (int i = 0; i < warm; i++) {
            Item it = items.get(i);
            segmenters.get(it.locale).computeSegments(it.text);
        }

        long t0 = System.nanoTime();
        List<List<Range>> allRanges = new ArrayList<>(items.size());
        for (Item item : items) {
            ISegmenter seg = segmenters.get(item.locale);
            seg.computeSegments(item.text);
            allRanges.add(new ArrayList<>(seg.getRanges()));
        }
        double elapsedMs = (System.nanoTime() - t0) / 1_000_000.0;

        StringBuilder out = new StringBuilder(items.size() * 128);
        out.append("{\"elapsed_ms\":").append(String.format(java.util.Locale.ROOT, "%.3f", elapsedMs));
        out.append(",\"results\":[");
        for (int i = 0; i < items.size(); i++) {
            if (i > 0) out.append(',');
            Item item = items.get(i);
            List<Range> ranges = allRanges.get(i);
            out.append("{\"id\":").append(jsonEscape(item.id));
            out.append(",\"locale\":").append(jsonEscape(item.locale));
            out.append(",\"segments\":[");
            for (int j = 0; j < ranges.size(); j++) {
                if (j > 0) out.append(',');
                Range r = ranges.get(j);
                int s = Math.max(0, Math.min(r.start, item.text.length()));
                int e = Math.max(s, Math.min(r.end, item.text.length()));
                String segText = item.text.substring(s, e);
                out.append("{\"text\":").append(jsonEscape(segText));
                out.append(",\"start_byte\":").append(utf8Offset(item.text, s));
                out.append(",\"end_byte\":").append(utf8Offset(item.text, e));
                out.append('}');
            }
            out.append("]}");
        }
        out.append("]}\n");
        System.out.print(out.toString());
    }
}
