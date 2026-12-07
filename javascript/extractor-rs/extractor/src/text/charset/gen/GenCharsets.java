import java.io.IOException;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.ByteBuffer;
import java.nio.CharBuffer;
import java.nio.charset.Charset;
import java.nio.charset.CharsetDecoder;
import java.nio.charset.CoderResult;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Objects;
import java.util.Random;
import java.util.TreeMap;

/**
 * Generates {@code ../tables.rs}: the charset names, aliases and decoding tables used by the Rust
 * charset module, derived only by observing the running JVM's {@link CharsetDecoder}s through their
 * public API. See README.md.
 *
 * <p>Usage: {@code java GenCharsets.java <output tables.rs>}
 */
public final class GenCharsets {
  /** Charsets decoded by hand-written Rust code, with the Rust {@code Kind} they map to. */
  private static final Map<String, String> HAND_WRITTEN = new LinkedHashMap<>();

  static {
    HAND_WRITTEN.put("UTF-8", "Kind::Utf8");
    HAND_WRITTEN.put("CESU-8", "Kind::Cesu8");
    HAND_WRITTEN.put("UTF-16", "Kind::Utf16(Bom::Detect, Endian::Big)");
    HAND_WRITTEN.put("x-UTF-16LE-BOM", "Kind::Utf16(Bom::Detect, Endian::Little)");
    HAND_WRITTEN.put("UTF-16BE", "Kind::Utf16(Bom::Keep, Endian::Big)");
    HAND_WRITTEN.put("UTF-16LE", "Kind::Utf16(Bom::Keep, Endian::Little)");
    HAND_WRITTEN.put("UTF-32", "Kind::Utf32(Bom::Detect, Endian::Big)");
    HAND_WRITTEN.put("UTF-32BE", "Kind::Utf32(Bom::Skip, Endian::Big)");
    HAND_WRITTEN.put("X-UTF-32BE-BOM", "Kind::Utf32(Bom::Skip, Endian::Big)");
    HAND_WRITTEN.put("UTF-32LE", "Kind::Utf32(Bom::Skip, Endian::Little)");
    HAND_WRITTEN.put("X-UTF-32LE-BOM", "Kind::Utf32(Bom::Skip, Endian::Little)");
    // Not a state machine: it picks a decoder by looking at the whole input.
    HAND_WRITTEN.put("x-JISAutoDetect", "Kind::JisAutoDetect");
  }

  /** Charsets whose decoders x-JISAutoDetect tries (see `machine.rs`). */
  private static final List<String> TRIAL_DECODERS =
      List.of("ISO-2022-JP", "EUC-JP", "Shift_JIS", "windows-31j");

  /** The longest byte sequence a decoder may need to look at before deciding. */
  private static final int MAX_DEPTH = 4;

  private static final int MAX_STATES = 4096;

  /** Escaped cells in a node row are encoded as this code point plus the special's index. */
  private static final int ESCAPE_BASE = 0xF0000;

  /** Rows of next states encode "stay" as this code point and state {@code s} as one plus s. */
  private static final int NEXT_BASE = 0x100;

  /** Next-state value meaning "stay in the current state". */
  private static final int STAY = 0xFFFF;

  // ---------------------------------------------------------------------------------------------
  // Probing a decoder.

  /** The outcome of decoding from a state: consumed bytes, output, error, or "needs more input". */
  private record Outcome(int consume, String out, boolean needsMore) {}

  private static final class Prober {
    final Charset cs;
    CharsetDecoder decoder;

    Prober(Charset cs) {
      this.cs = cs;
    }

    /**
     * Replays {@code entry} on a new decoder, leaving it in the state it reaches. (Some decoders,
     * e.g. x-ISCII91's, keep state across {@code reset()}.)
     */
    void enter(byte[] entry) {
      decoder = cs.newDecoder();
      decoder.onMalformedInput(CodingErrorAction.REPLACE);
      decoder.onUnmappableCharacter(CodingErrorAction.REPLACE);
      decoder.decode(ByteBuffer.wrap(entry), CharBuffer.allocate(entry.length * 4 + 16), false);
    }

    /** The first decoding step after {@code entry} on input {@code q} that may continue. */
    Outcome step(byte[] entry, byte[] q) {
      enter(entry);
      decoder.onMalformedInput(CodingErrorAction.REPORT);
      decoder.onUnmappableCharacter(CodingErrorAction.REPORT);
      ByteBuffer in = ByteBuffer.wrap(q);
      CharBuffer out = CharBuffer.allocate(64);
      CoderResult cr = decoder.decode(in, out, false);
      out.flip();
      int pos = in.position();
      if (cr.isError() && pos == 0) {
        return new Outcome(cr.length(), decoder.replacement(), false);
      }
      if (cr.isOverflow()) {
        throw new IllegalStateException("overflow");
      }
      if (TRIAL_DECODERS.contains(decoder.charset().name()) && out.toString().indexOf('\uFFFD') >= 0) {
        // x-JISAutoDetect tells malformed input apart from mapped characters by the output.
        throw new IllegalStateException("U+FFFD is a mapped character");
      }
      if (pos == 0) {
        if (out.length() != 0) {
          throw new IllegalStateException("output without consuming input");
        }
        return new Outcome(0, "", true);
      }
      return new Outcome(pos, out.toString(), false);
    }

    /** Output of decoding {@code q} to the end of input (with flushing) after {@code entry}. */
    String finish(byte[] entry, byte[] q) {
      enter(entry);
      CharBuffer out = CharBuffer.allocate(q.length * 4 + 64);
      CoderResult cr = decoder.decode(ByteBuffer.wrap(q), out, true);
      if (cr.isOverflow() || decoder.flush(out).isOverflow()) {
        throw new IllegalStateException("overflow");
      }
      out.flip();
      return out.toString();
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Deriving a state machine: per decoder state, a trie over the next input bytes whose leaves say
  // how many bytes the decoder consumes, what it outputs and which state it then is in.

  /** A raw trie entry: a child node, or a leaf. */
  private sealed interface Entry permits Child, Leaf, Gb4 {}

  private record Child(int node) implements Entry {}

  private record Leaf(int consume, String out, int next) implements Entry {}

  /** GB18030 four-byte sequence (b1 b2 b3 b4 with b2 in 0x30..=0x39), decoded algorithmically. */
  private record Gb4() implements Entry {}

  private static final class RawNode {
    final Entry[] entries = new Entry[256];
    String eof;
  }

  private static final class Machine {
    final Charset cs;
    final Prober prober;
    final boolean gb18030;
    final List<RawNode> nodes = new ArrayList<>();
    final List<byte[]> stateEntries = new ArrayList<>();
    final List<Integer> stateRoots = new ArrayList<>();
    final List<String> stateFlush = new ArrayList<>();
    final Map<String, Integer> statesByFingerprint = new HashMap<>();
    final Map<String, Integer> statesByEntry = new HashMap<>();
    final Map<Leaf, Leaf> leaves = new HashMap<>();

    Machine(Charset cs) {
      this.cs = cs;
      this.prober = new Prober(cs);
      this.gb18030 = cs.name().equals("GB18030");
    }

    static final byte[][] FINGERPRINT_PROBES = fingerprintProbes();

    /** Short inputs that tell decoder states apart (ISO-2022 shifts and designations, EUC, SO/SI). */
    static byte[][] fingerprintProbes() {
      List<byte[]> probes = new ArrayList<>();
      byte[] all = new byte[256];
      for (int b = 0; b < 256; b++) {
        all[b] = (byte) b;
      }
      probes.add(all);
      probes.add(bytes(0x1b, 'N', 0x21, 0x41, 0x61, 0x7e, 0x1b, 'N', 0xa1, 0xe1));
      probes.add(bytes(0x1b, 'O', 0x21, 0x21, 0x41, 0x61));
      probes.add(
          bytes(0x0e, 0x21, 0x21, 0x30, 0x21, 0x51, 0x21, 0x6e, 0x7e, 0x0f, 0x41, 0x0e, 0xa1, 0xa1,
              0x41, 0x42, 0x0a, 0x41, 0x42));
      probes.add(
          bytes(0xa1, 0xa1, 0xb0, 0xa1, 0xc4, 0xe3, 0x8e, 0xa1, 0xa1, 0xa1, 0x8f, 0xa2, 0xb1, 0x81,
              0x40, 0x88, 0x9f, 0x41, 0x42));
      probes.add(bytes(0x0a, 0x0e, 0x21, 0x21, 0x0d, 0x0a, 0x21, 0x21));
      probes.add(bytes(0x41, 0x42, 0x40, 0x41, 0x45, 0x61));
      // ISO-2022-JP restores the mode saved by SO at SI; ASCII and JIS-Roman differ at 5C and 7E.
      probes.add(bytes(0x0f, 0x5c, 0x7e, 0x21, 0x21));
      byte[] indic = new byte[128 * 6];
      for (int b = 0x80; b < 0x100; b++) {
        System.arraycopy(bytes(b, 0xe8, b, 0xe9, 0xda, 0x41), 0, indic, (b - 0x80) * 6, 6);
      }
      probes.add(indic);
      for (int b = 0; b < 256; b++) {
        probes.add(bytes(b, 0x41));
      }
      byte[] random = new byte[300];
      new Random(42).nextBytes(random);
      probes.add(random);
      probes.add(new byte[0]);
      return probes.toArray(new byte[0][]);
    }

    String fingerprint(byte[] entry) {
      StringBuilder sb = new StringBuilder();
      for (byte[] probe : FINGERPRINT_PROBES) {
        sb.append(prober.finish(entry, probe)).append('\u0000');
      }
      return sb.toString();
    }

    /** The state reached by consuming {@code entry} from the initial state. */
    int state(byte[] entry) {
      String key = new String(entry, StandardCharsets.ISO_8859_1);
      Integer known = statesByEntry.get(key);
      if (known != null) {
        return known;
      }
      String fp = fingerprint(entry);
      Integer id = statesByFingerprint.get(fp);
      if (id == null) {
        id = stateEntries.size();
        if (id >= MAX_STATES) {
          throw new IllegalStateException("too many states");
        }
        stateEntries.add(entry);
        statesByFingerprint.put(fp, id);
      }
      statesByEntry.put(key, id);
      return id;
    }

    void derive() {
      state(new byte[0]);
      for (int s = 0; s < stateEntries.size(); s++) {
        stateRoots.add(build(s, new byte[0]));
        stateFlush.add(prober.finish(stateEntries.get(s), new byte[0]));
      }
    }

    int build(int s, byte[] p) {
      byte[] entry = stateEntries.get(s);
      RawNode node = new RawNode();
      int id = nodes.size();
      nodes.add(node);
      node.eof = prober.finish(entry, p);
      for (int b = 0; b < 256; b++) {
        byte[] q = Arrays.copyOf(p, p.length + 1);
        q[p.length] = (byte) b;
        if (gb18030 && s == 0 && p.length == 1 && b >= 0x30 && b <= 0x39) {
          node.entries[b] = new Gb4();
          continue;
        }
        Outcome o = prober.step(entry, q);
        if (o.needsMore()) {
          if (q.length >= MAX_DEPTH) {
            throw new IllegalStateException("needs more than " + MAX_DEPTH + " bytes");
          }
          node.entries[b] = new Child(build(s, q));
        } else {
          byte[] next = Arrays.copyOf(entry, entry.length + o.consume());
          System.arraycopy(q, 0, next, entry.length, o.consume());
          int ns = state(next);
          node.entries[b] = leaves.computeIfAbsent(new Leaf(o.consume(), o.out(), ns == s ? STAY : ns), l -> l);
        }
      }
      return id;
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Global pools shared by all machines: nodes, specials and a text pool of code points.

  private static final StringBuilder POOL = new StringBuilder();
  private static final Map<String, Integer> POOL_INDEX = new HashMap<>();
  /** A node literal around its row offset, e.g. {@code n(lo, hi, consume, } row {@code , sbase)}. */
  private record NodeLiteral(String head, int row, String tail) {}

  private static final List<NodeLiteral> NODE_LITERALS = new ArrayList<>();
  private static final Map<String, Integer> NODE_INDEX = new HashMap<>();
  private static final List<String> SPECIAL_LITERALS = new ArrayList<>();

  /** The text of U+FFFD, the end-of-input output of the nodes written with {@code n}. */
  private static String replacementText;

  /** Interns {@code cps} (a code point string) in the pool and returns its code point offset. */
  private static int pool(String cps) {
    Integer known = POOL_INDEX.get(cps);
    if (known != null) {
      return known;
    }
    if (cps.length() > 8) {
      int found = POOL.indexOf(cps);
      if (found >= 0) {
        int at = POOL.codePointCount(0, found);
        POOL_INDEX.put(cps, at);
        return at;
      }
    }
    int at = poolLength;
    POOL.append(cps);
    poolLength += cps.codePointCount(0, cps.length());
    POOL_INDEX.put(cps, at);
    return at;
  }

  private static int poolLength;

  private static String text(String s) {
    checkNoLoneSurrogates(s);
    int start = pool(s);
    return "T(" + start + ", " + s.codePointCount(0, s.length()) + ")";
  }

  private static void checkNoLoneSurrogates(String s) {
    for (int i = 0; i < s.length(); i++) {
      char c = s.charAt(i);
      if (Character.isHighSurrogate(c) && i + 1 < s.length() && Character.isLowSurrogate(s.charAt(i + 1))) {
        i++;
      } else if (Character.isSurrogate(c)) {
        throw new IllegalStateException("lone surrogate in decoder output");
      }
    }
  }

  private static String specialLiteral(Entry e, Map<Integer, Integer> canonicalNodes) {
    if (e instanceof Child c) {
      return "S::Child(" + canonicalNodes.get(c.node()) + ")";
    } else if (e instanceof Gb4) {
      return "S::Gb4";
    } else {
      Leaf l = (Leaf) e;
      return "S::Leaf(" + l.consume() + ", " + l.next() + ", " + text(l.out()) + ")";
    }
  }

  /** Whether {@code e} outputs a single code point that can be stored in a row. */
  private static boolean isSingle(Entry e) {
    if (!(e instanceof Leaf l)) {
      return false;
    }
    checkNoLoneSurrogates(l.out());
    return l.out().codePointCount(0, l.out().length()) == 1 && l.out().codePointAt(0) < ESCAPE_BASE;
  }

  /** Canonicalises raw node {@code id} (and its children) into the global node pool. */
  private static int canonical(Machine m, int id, Map<Integer, Integer> done) {
    Integer known = done.get(id);
    if (known != null) {
      return known;
    }
    RawNode raw = m.nodes.get(id);
    for (Entry e : raw.entries) {
      if (e instanceof Child c) {
        canonical(m, c.node(), done);
      }
    }
    // Leaves that output one character and consume the most common number of bytes (among such
    // leaves other than U+FFFD) are stored as plain cells, with their next state from the node or
    // from a row of next states.
    Map<Integer, Integer> consumeCounts = new HashMap<>();
    for (Entry e : raw.entries) {
      if (isSingle(e) && e instanceof Leaf l && !l.out().equals("\uFFFD")) {
        consumeCounts.merge(l.consume(), 1, Integer::sum);
      }
    }
    int consume =
        consumeCounts.entrySet().stream()
            .max(Map.Entry.<Integer, Integer>comparingByValue().thenComparing(Map.Entry.comparingByKey()))
            .map(Map.Entry::getKey)
            .orElse(1);
    String[] specials = new String[256];
    for (int b = 0; b < 256; b++) {
      Entry e = raw.entries[b];
      if (!(isSingle(e) && e instanceof Leaf l && l.consume() == consume)) {
        specials[b] = specialLiteral(raw.entries[b], done);
      }
    }
    // The default entry (for bytes outside lo..=hi) is the most common special.
    Map<String, Integer> specialCounts = new HashMap<>();
    for (String s : specials) {
      if (s != null) {
        specialCounts.merge(s, 1, Integer::sum);
      }
    }
    String def =
        specialCounts.entrySet().stream()
            .max(Map.Entry.<String, Integer>comparingByValue().thenComparing(Map.Entry.comparingByKey()))
            .map(Map.Entry::getKey)
            .orElse(null);
    int lo = 0;
    int hi = 255;
    if (def != null) {
      while (lo <= hi && def.equals(specials[lo])) {
        lo++;
      }
      while (hi >= lo && def.equals(specials[hi])) {
        hi--;
      }
    }
    if (lo > hi) {
      // Every byte takes the default.
      lo = 1;
      hi = 0;
    }
    List<String> nodeSpecials = new ArrayList<>();
    if (def != null) {
      nodeSpecials.add(def);
    }
    StringBuilder row = new StringBuilder();
    StringBuilder nexts = new StringBuilder();
    java.util.Set<Integer> cellNexts = new java.util.TreeSet<>();
    for (int b = lo; b <= hi; b++) {
      int next = specials[b] == null ? ((Leaf) raw.entries[b]).next() : STAY;
      nexts.appendCodePoint(NEXT_BASE + (next == STAY ? 0 : next + 1));
      if (specials[b] == null) {
        cellNexts.add(next);
        row.append(((Leaf) raw.entries[b]).out());
      } else {
        int k = nodeSpecials.indexOf(specials[b]);
        if (k < 0) {
          k = nodeSpecials.size();
          nodeSpecials.add(specials[b]);
        }
        row.appendCodePoint(ESCAPE_BASE + k);
      }
    }
    checkNoLoneSurrogates(raw.eof);
    int next = cellNexts.size() == 1 ? cellNexts.iterator().next() : STAY;
    String nextsRef = cellNexts.size() > 1 ? Integer.toString(pool(nexts.toString())) : "NO_ROW";
    String key = lo + "," + hi + "," + consume + "," + next + "," + nextsRef + "," + row + "," + raw.eof + "," + nodeSpecials;
    Integer existing = NODE_INDEX.get(key);
    if (existing == null) {
      // Reuse an earlier occurrence of the same run of specials.
      int sbase = Collections.indexOfSubList(SPECIAL_LITERALS, nodeSpecials);
      if (sbase < 0) {
        sbase = SPECIAL_LITERALS.size();
        SPECIAL_LITERALS.addAll(nodeSpecials);
      }
      int rowRef = hi >= lo ? pool(row.toString()) : 0;
      String eof = text(raw.eof);
      existing = NODE_LITERALS.size();
      if (next == STAY && nextsRef.equals("NO_ROW") && raw.eof.equals("\uFFFD")) {
        replacementText = eof;
        NODE_LITERALS.add(new NodeLiteral("n(" + lo + ", " + hi + ", " + consume + ", ", rowRef, ", " + sbase + ")"));
      } else {
        NODE_LITERALS.add(new NodeLiteral(
            "N(" + lo + ", " + hi + ", " + consume + ", " + next + ", " + nextsRef + ", ", rowRef, ", " + sbase + ", "
                + eof + ")"));
      }
      NODE_INDEX.put(key, existing);
    }
    done.put(id, existing);
    return existing;
  }

  // ---------------------------------------------------------------------------------------------
  // GB18030 four-byte sequences.

  private static String gb18030Ranges(Charset cs) {
    // Verify the shape of four-byte sequences exhaustively against the decoder, and collect the
    // linear runs of index -> code point.
    Prober p = new Prober(cs);
    byte[] none = new byte[0];
    List<String> runs = new ArrayList<>();
    int runStart = -1;
    int runCp = -1;
    int runLen = 0;
    for (int b1 = 0x81; b1 <= 0xfe; b1++) {
      for (int b2 = 0x30; b2 <= 0x39; b2++) {
        expect(p.finish(none, bytes(b1, b2)), "\uFFFD", b1, b2);
        for (int b3 = 0; b3 < 256; b3++) {
          // The decoder waits for four bytes; with fewer at the end of input, it outputs one U+FFFD.
          expect(p.step(none, bytes(b1, b2, b3)), new Outcome(0, "", true), b1, b2, b3);
          expect(p.finish(none, bytes(b1, b2, b3)), "\uFFFD", b1, b2, b3);
          boolean valid3 = b3 >= 0x81 && b3 <= 0xfe;
          for (int b4 = 0; b4 < 256; b4++) {
            boolean valid4 = b4 >= 0x30 && b4 <= 0x39;
            if (!valid4 && b2 != 0x30 && !(b4 == 0 || b4 == 0x2f || b4 == 0x3a || b4 == 0x81 || b4 == 0xff)) {
              continue; // invalid fourth bytes are checked exhaustively for b2 = 0x30 only
            }
            if (!valid3 && b2 != 0x30 && !valid4 && b4 != 0) {
              continue;
            }
            Outcome o4 = p.step(none, bytes(b1, b2, b3, b4));
            if (!valid3) {
              expect(o4, new Outcome(3, "\uFFFD", false), b1, b2, b3, b4);
              continue;
            }
            if (!valid4) {
              expect(o4, new Outcome(4, "\uFFFD", false), b1, b2, b3, b4);
              continue;
            }
            if (o4.consume() != 4 || o4.needsMore()) {
              throw new IllegalStateException("GB18030 four-byte shape " + o4);
            }
            int index = (((b1 - 0x81) * 10 + (b2 - 0x30)) * 126 + (b3 - 0x81)) * 10 + (b4 - 0x30);
            checkNoLoneSurrogates(o4.out());
            int cp = o4.out().codePointAt(0);
            if (o4.out().codePointCount(0, o4.out().length()) != 1) {
              throw new IllegalStateException("GB18030 multi-char output");
            }
            if (cp == 0xFFFD) {
              continue;
            }
            if (runStart >= 0 && index == runStart + runLen && cp == runCp + runLen) {
              runLen++;
            } else {
              if (runStart >= 0) {
                runs.add("(" + runStart + ", " + runCp + ", " + runLen + ")");
              }
              runStart = index;
              runCp = cp;
              runLen = 1;
            }
          }
        }
      }
    }
    runs.add("(" + runStart + ", " + runCp + ", " + runLen + ")");
    // The decoder is stateless after a four-byte sequence.
    Machine m = new Machine(cs);
    String fp0 = m.fingerprint(none);
    if (!fp0.equals(m.fingerprint(bytes(0x81, 0x30, 0x81, 0x30)))
        || !fp0.equals(m.fingerprint(bytes(0x81, 0x30, 0x81)))) {
      throw new IllegalStateException("GB18030 four-byte sequences change the decoder state");
    }
    return "/// GB18030 four-byte sequences: (linear index, first code point, length) runs; other\n"
        + "/// indices decode to U+FFFD.\n"
        + "pub(super) static GB18030_RANGES: [(u32, u32, u32); " + runs.size() + "] = [\n" + rows(runs) + "];\n";
  }

  private static void expect(Object actual, Object expected, int... bs) {
    if (!Objects.equals(actual, expected)) {
      throw new IllegalStateException(
          "GB18030 four-byte shape at " + Arrays.toString(bs) + ": " + actual + " != " + expected);
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Self-check: simulate a machine in Java and compare with new String(bytes, cs).

  private static String simulate(Machine m, byte[] in) {
    StringBuilder out = new StringBuilder();
    int state = 0;
    int i = 0;
    while (true) {
      if (i == in.length) {
        out.append(m.stateFlush.get(state));
        return out.toString();
      }
      RawNode node = m.nodes.get(m.stateRoots.get(state));
      int j = i;
      while (true) {
        if (j == in.length) {
          out.append(node.eof);
          return out.toString();
        }
        Entry e = node.entries[in[j] & 0xff];
        if (e instanceof Child c) {
          node = m.nodes.get(c.node());
          j++;
        } else if (e instanceof Gb4) {
          // The shape is checked exhaustively by gb18030Ranges; only the mapping comes from the JVM.
          if (in.length - i < 4) {
            out.append('\uFFFD');
            return out.toString();
          } else if (!inRange(in[i + 2], 0x81, 0xfe)) {
            out.append('\uFFFD');
            i += 3;
          } else if (!inRange(in[i + 3], 0x30, 0x39)) {
            out.append('\uFFFD');
            i += 4;
          } else {
            out.append(new String(in, i, 4, m.cs));
            i += 4;
          }
          break;
        } else {
          Leaf l = (Leaf) e;
          out.append(l.out());
          i += l.consume();
          if (l.next() != STAY) {
            state = l.next();
          }
          break;
        }
      }
    }
  }

  private static boolean inRange(byte b, int lo, int hi) {
    return (b & 0xff) >= lo && (b & 0xff) <= hi;
  }

  private static void selfCheck(Machine m) {
    Random r = new Random(m.cs.name().hashCode());
    byte[] interesting = bytes(0x1b, 0x0e, 0x0f, '$', '(', ')', '*', '+', '.', 'A', 'B', 'C', 'D', 'G', 'H',
        '@', 'J', 'I', 'N', 'O', 'F', '\n', '\r', 0x8e, 0x8f, 0xa1, 0xfe, 0x81, 0x30, 0x40, 0xe8, 0xe9, 0xd9);
    for (int t = 0; t < 20000; t++) {
      byte[] in = new byte[1 + r.nextInt(24)];
      for (int k = 0; k < in.length; k++) {
        int mode = r.nextInt(3);
        in[k] = mode == 0 ? interesting[r.nextInt(interesting.length)] : (byte) r.nextInt(256);
      }
      String expected = new String(in, m.cs);
      String actual = simulate(m, in);
      if (!expected.equals(actual)) {
        throw new IllegalStateException(
            "self-check failed for " + m.cs.name() + " on " + hex(in) + ": " + hex(expected) + " != " + hex(actual));
      }
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Name lookup.

  /** Non-ASCII characters that some charset providers match as these ASCII letters in names. */
  private static final Map<Character, Character> NAME_FOLDS =
      Map.of('\u0130', 'i', '\u0131', 'i', '\u017F', 's', '\u212A', 'k');

  private static boolean lookupFinds(String name, Charset cs) {
    try {
      return Charset.forName(name).equals(cs);
    } catch (IllegalArgumentException e) {
      return false;
    }
  }

  /**
   * Whether {@code Charset.forName} finds {@code cs} under names in which ASCII letters are replaced
   * by {@link #NAME_FOLDS}. Some charset providers fold the case of names character by character,
   * others only ASCII.
   */
  private static boolean foldsNonAsciiCase(Charset cs) {
    List<String> names = new ArrayList<>(cs.aliases());
    names.add(cs.name());
    Boolean folds = null;
    for (String name : names) {
      String lower = name.toLowerCase(Locale.ROOT);
      List<String> variants = new ArrayList<>();
      for (Map.Entry<Character, Character> fold : NAME_FOLDS.entrySet()) {
        for (int i = 0; i < name.length(); i++) {
          if (lower.charAt(i) == fold.getValue()) {
            variants.add(name.substring(0, i) + fold.getKey() + name.substring(i + 1));
          }
        }
        variants.add(lower.replace(fold.getValue(), fold.getKey()));
      }
      for (String v : variants) {
        if (v.equals(lower)) {
          continue;
        }
        boolean found = lookupFinds(v, cs);
        if (folds != null && folds != found) {
          throw new IllegalStateException("inconsistent non-ASCII name lookup for " + v);
        }
        folds = found;
      }
    }
    return folds != null && folds;
  }

  /** Checks that no other non-ASCII character whose case maps to ASCII matches in names. */
  private static void checkNameFolds() {
    for (char c = 0x80; c < 0xFFFF; c++) {
      if (NAME_FOLDS.containsKey(c)) {
        continue;
      }
      String s = String.valueOf(c);
      for (String mapped : List.of(s.toLowerCase(Locale.ROOT), s.toUpperCase(Locale.ROOT),
          String.valueOf(Character.toLowerCase(c)), String.valueOf(Character.toUpperCase(c)))) {
        String ascii = mapped.toLowerCase(Locale.ROOT);
        if (!ascii.chars().allMatch(x -> x < 0x80) ) {
          continue;
        }
        for (Charset cs : Charset.availableCharsets().values()) {
          List<String> names = new ArrayList<>(cs.aliases());
          names.add(cs.name());
          for (String name : names) {
            int at = name.toLowerCase(Locale.ROOT).indexOf(ascii);
            if (at >= 0 && lookupFinds(name.substring(0, at) + c + name.substring(at + ascii.length()), cs)) {
              throw new IllegalStateException("unexpected non-ASCII name match: U+" + Integer.toHexString(c));
            }
          }
        }
      }
    }
  }

  // ---------------------------------------------------------------------------------------------
  // SBCS detection.

  /** The 256 decoded characters if {@code cs} decodes every byte independently to one char. */
  private static String singleByteTable(Charset cs) {
    String[] t = new String[256];
    for (int b = 0; b < 256; b++) {
      t[b] = new String(new byte[] {(byte) b}, cs);
      if (t[b].length() != 1 || Character.isSurrogate(t[b].charAt(0))) {
        return null;
      }
    }
    for (int x = 0; x < 256; x++) {
      for (int y = 0; y < 256; y++) {
        if (!new String(new byte[] {(byte) x, (byte) y}, cs).equals(t[x] + t[y])) {
          return null;
        }
      }
    }
    return String.join("", t);
  }

  // ---------------------------------------------------------------------------------------------
  // Rust output.

  /** Pool run markers: {@code REPEAT + n} repeats the previous code point n more times. */
  private static final int REPEAT = 0x100000;

  /** {@code INCREMENT + n} continues with the n code points after the previous one. */
  private static final int INCREMENT = 0x108000;

  /** Repeated pool text of at least this many shortened code points becomes a copy. */
  private static final int MIN_COPY = 16;

  /**
   * Shortens the pool (expanded by `machine.rs`): runs of equal or consecutive code points become a
   * code point and a marker, and repeats of earlier text become {@code copies}: (pool offset, source
   * offset, length) in code points, with the source before the pool offset.
   */
  private static String compress(String pool, List<String> copies) {
    int[] cps = pool.codePoints().toArray();
    // Tokens: a code point and its run marker, if any, starting at pool offset starts[t].
    List<String> tokens = new ArrayList<>();
    List<Integer> starts = new ArrayList<>();
    for (int i = 0; i < cps.length; ) {
      if (cps[i] >= REPEAT) {
        throw new IllegalStateException("pool code point in the marker range");
      }
      StringBuilder sb = new StringBuilder().appendCodePoint(cps[i]);
      int delta = -1;
      int n = 0;
      for (int d = 0; d <= 1 && n == 0; d++) {
        while (i + n + 1 < cps.length && cps[i + n + 1] == cps[i + n] + d && n < 0x7fff) {
          n++;
        }
        delta = d;
        if (n < 2) {
          n = 0;
        }
      }
      if (n > 0) {
        sb.appendCodePoint((delta == 0 ? REPEAT : INCREMENT) + n);
      }
      tokens.add(sb.toString());
      starts.add(i);
      i += n + 1;
    }
    starts.add(cps.length);
    int count = tokens.size();
    int[] cost = new int[count + 1];
    for (int t = 0; t < count; t++) {
      cost[t + 1] = cost[t] + tokens.get(t).codePointCount(0, tokens.get(t).length());
    }
    // Greedily copy the longest earlier run of tokens among the last 64 that start with the same
    // four tokens.
    Map<List<String>, Integer> last = new HashMap<>();
    int[] prev = new int[count];
    StringBuilder sb = new StringBuilder();
    for (int t = 0, indexed = 0; t < count; ) {
      int len = 0;
      int from = 0;
      int s = t + 4 <= count ? last.getOrDefault(tokens.subList(t, t + 4), -1) : -1;
      for (int tries = 0; s >= 0 && tries < 64; s = prev[s], tries++) {
        int m = 0;
        while (s + m < t && t + m < count && tokens.get(s + m).equals(tokens.get(t + m))) {
          m++;
        }
        if (m > len) {
          len = m;
          from = s;
        }
      }
      int next = t + 1;
      if (cost[t + len] - cost[t] >= MIN_COPY) {
        copies.add("(" + starts.get(t) + ", " + starts.get(from) + ", " + (starts.get(t + len) - starts.get(t)) + ")");
        next = t + len;
      } else {
        sb.append(tokens.get(t));
      }
      for (; indexed < next && indexed + 4 <= count; indexed++) {
        prev[indexed] = last.getOrDefault(tokens.subList(indexed, indexed + 4), -1);
        last.put(tokens.subList(indexed, indexed + 4), indexed);
      }
      t = next;
    }
    return sb.toString();
  }

  /** {@code (count, special)} runs, in which children of consecutive nodes form one run. */
  private static List<String> childRuns(List<String> specials) {
    List<String> runs = new ArrayList<>();
    for (int i = 0; i < specials.size(); ) {
      String first = specials.get(i);
      int n = 1;
      if (first.startsWith("S::Child(")) {
        int k = Integer.parseInt(first.substring(9, first.length() - 1));
        while (i + n < specials.size() && specials.get(i + n).equals("S::Child(" + (k + n) + ")")) {
          n++;
        }
      }
      runs.add("(" + n + ", " + first + ")");
      i += n;
    }
    return runs;
  }

  /** {@code (count, stride, node)} runs of nodes that differ only in rows {@code stride} cells apart. */
  private static List<String> strideRuns(List<NodeLiteral> nodes) {
    List<String> runs = new ArrayList<>();
    for (int i = 0; i < nodes.size(); ) {
      NodeLiteral first = nodes.get(i);
      int stride = i + 1 < nodes.size() ? nodes.get(i + 1).row() - first.row() : 0;
      int n = 1;
      while (stride > 0 && i + n < nodes.size()
          && nodes.get(i + n).equals(new NodeLiteral(first.head(), first.row() + n * stride, first.tail()))) {
        n++;
      }
      runs.add("(" + n + ", " + (n > 1 ? stride : 0) + ", " + first.head() + first.row() + first.tail() + ")");
      i += n;
    }
    return runs;
  }

  /** The items of an array literal, packed into lines of at most 100 characters. */
  private static String rows(List<String> items) {
    StringBuilder sb = new StringBuilder();
    StringBuilder line = new StringBuilder("   ");
    for (String item : items) {
      if (line.length() > 3 && line.length() + item.length() + 2 > 100) {
        sb.append(line).append('\n');
        line.setLength(3);
      }
      line.append(' ').append(item).append(',');
    }
    return sb.append(line).append('\n').toString();
  }

  private static String rustString(String s, int width) {
    StringBuilder sb = new StringBuilder("\"");
    int col = 0;
    for (int i = 0; i < s.length(); ) {
      int cp = s.codePointAt(i);
      i += Character.charCount(cp);
      if (col >= width) {
        sb.append("\\\n    ");
        col = 0;
      }
      if (cp == '"' || cp == '\\') {
        sb.append('\\').append((char) cp);
      } else if (cp >= 0x20 && cp < 0x7f && !(cp == ' ' && col == 0)) {
        sb.append((char) cp);
      } else if (cp >= 0xa0 && printable(cp) && !(col == 0 && Character.getType(cp) == Character.SPACE_SEPARATOR)) {
        sb.appendCodePoint(cp);
      } else {
        // Also escapes whitespace after a line continuation, which would be skipped.
        sb.append(String.format("\\u{%x}", cp));
      }
      col++;
    }
    return sb.append('"').toString();
  }

  /** Characters written literally: all but controls, format characters and unassigned ones. */
  private static boolean printable(int cp) {
    switch (Character.getType(cp)) {
      case Character.CONTROL, Character.FORMAT, Character.SURROGATE, Character.UNASSIGNED,
          Character.LINE_SEPARATOR, Character.PARAGRAPH_SEPARATOR -> {
        return false;
      }
      default -> {
        return true;
      }
    }
  }

  private static String hex(byte[] b) {
    StringBuilder sb = new StringBuilder();
    for (byte x : b) {
      sb.append(String.format("%02x", x & 0xff));
    }
    return sb.toString();
  }

  private static String hex(String s) {
    StringBuilder sb = new StringBuilder();
    for (char c : s.toCharArray()) {
      sb.append(String.format("%04x ", (int) c));
    }
    return sb.toString().trim();
  }

  private static byte[] bytes(int... bs) {
    byte[] r = new byte[bs.length];
    for (int i = 0; i < bs.length; i++) {
      r[i] = (byte) bs[i];
    }
    return r;
  }

  public static void main(String[] args) throws IOException {
    if (args.length != 1) {
      System.err.println("usage: java GenCharsets.java <output tables.rs>");
      System.exit(2);
    }
    StringWriter buf = new StringWriter();
    PrintWriter out = new PrintWriter(buf);
    String jdk = System.getProperty("java.vm.vendor") + " " + System.getProperty("java.runtime.version");
    out.println("// @generated by gen/GenCharsets.java from the decoders of " + jdk + ".");
    out.println("// Do not edit; see gen/README.md.");
    out.println();
    out.println("#![allow(clippy::unreadable_literal, clippy::unicode_not_nfc)]");
    out.println();
    out.println("use super::{Bom, Endian, Kind, N, NO_ROW, S, State, T, nodes, specials};");
    out.println();

    List<String> charsets = new ArrayList<>();
    List<String> names = new ArrayList<>();
    TreeMap<String, Integer> aliases = new TreeMap<>();
    List<String> sbcs = new ArrayList<>();
    List<String> sbcsNames = new ArrayList<>();
    List<String> machines = new ArrayList<>();
    Map<String, Integer> machineIndex = new HashMap<>();
    String gbRanges = null;
    checkNameFolds();
    for (Charset cs : Charset.availableCharsets().values()) {
      String name = cs.name();
      long t0 = System.nanoTime();
      String kind = HAND_WRITTEN.get(name);
      String how;
      if (kind != null) {
        how = "hand-written";
      } else if (singleByteTable(cs) instanceof String table) {
        int k = sbcs.indexOf(table);
        if (k < 0) {
          k = sbcs.size();
          sbcs.add(table);
          sbcsNames.add(name);
        }
        kind = "Kind::Sbcs(" + k + ")";
        how = "single-byte";
      } else {
        Machine m = new Machine(cs);
        m.derive();
        selfCheck(m);
        Map<Integer, Integer> done = new HashMap<>();
        StringBuilder states = new StringBuilder("&[");
        for (int s = 0; s < m.stateRoots.size(); s++) {
          states.append("State(").append(canonical(m, m.stateRoots.get(s), done)).append(", ")
              .append(text(m.stateFlush.get(s))).append("), ");
        }
        String lit = states.append("]").toString();
        Integer k = machineIndex.get(lit);
        if (k == null) {
          k = machines.size();
          machines.add("    // " + name + "\n    " + lit + ",\n");
          machineIndex.put(lit, k);
        }
        if (m.gb18030) {
          gbRanges = gb18030Ranges(cs);
        }
        kind = "Kind::Machine(" + k + ")";
        how = "machine: " + m.stateRoots.size() + " states, " + m.nodes.size() + " raw nodes";
      }
      System.err.printf("%-20s %s (%d ms)%n", name, how, (System.nanoTime() - t0) / 1_000_000);
      int id = names.size();
      names.add(name);
      charsets.add("(\"" + name + "\", " + kind + ", " + foldsNonAsciiCase(cs) + ")");
      aliases.put(name.toLowerCase(Locale.ROOT), id);
      for (String alias : cs.aliases()) {
        aliases.put(alias.toLowerCase(Locale.ROOT), id);
      }
    }

    for (String n : List.of("UTF-8", "UTF-16BE", "UTF-16LE")) {
      out.println("pub(super) const " + n.replace('-', '_') + ": u8 = " + names.indexOf(n) + ";");
    }
    for (String n : TRIAL_DECODERS) {
      out.println("pub(super) const " + n.replace('-', '_').toUpperCase(Locale.ROOT) + ": u8 = " + names.indexOf(n) + ";");
    }
    out.println();
    out.println("/// Canonical charset names (as `Charset.name()`), how to decode them, and whether their names");
    out.println("/// also match with U+0130 or U+0131 for `i`, U+017F for `s` and U+212A for `k`.");
    out.println("pub(super) static CHARSETS: [(&str, Kind, bool); " + names.size() + "] = [");
    out.print(rows(charsets));
    out.println("];");
    out.println();
    out.println("/// Lower-cased canonical names and aliases, sorted, with their index in `CHARSETS`.");
    out.println("pub(super) static NAMES: [(&str, u8); " + aliases.size() + "] = [");
    out.print(rows(aliases.entrySet().stream().map(e -> "(\"" + e.getKey() + "\", " + e.getValue() + ")").toList()));
    out.println("];");
    out.println();
    out.println("/// Single-byte charsets: the character each byte decodes to. ASCII-compatible ones omit the");
    out.println("/// bytes below 0x80, which decode to themselves.");
    out.println("pub(super) static SBCS: [&str; " + sbcs.size() + "] = [");
    String ascii = new String(bytes(java.util.stream.IntStream.range(0, 128).toArray()), StandardCharsets.ISO_8859_1);
    for (int i = 0; i < sbcs.size(); i++) {
      String table = sbcs.get(i);
      out.println("    // " + sbcsNames.get(i));
      out.println("    " + rustString(table.startsWith(ascii) ? table.substring(128) : table, 64) + ",");
    }
    out.println("];");
    out.println();
    out.println("/// Multi-byte and stateful charsets: the states of each decoder.");
    out.println("pub(super) static MACHINES: [&[State]; " + machines.size() + "] = [");
    machines.forEach(out::print);
    out.println("];");
    out.println();
    out.println("/// The most common node: all cells stay in the current state, and U+FFFD at the end of input.");
    out.println("const fn n(lo: u8, hi: u8, consume: u8, row: u32, sbase: u32) -> N {");
    out.println("    N(lo, hi, consume, " + STAY + ", NO_ROW, row, sbase, " + replacementText + ")");
    out.println("}");
    out.println();
    out.println("/// Trie nodes of all machines.");
    out.println("pub(super) static NODES: [N; " + NODE_LITERALS.size() + "] = nodes(&[");
    out.print(rows(strideRuns(NODE_LITERALS)));
    out.println("]);");
    out.println();
    out.println("/// Trie entries that are not plain cells, referenced by `N`.");
    out.println("pub(super) static SPECIALS: [S; " + SPECIAL_LITERALS.size() + "] = specials(&[");
    out.print(rows(childRuns(SPECIAL_LITERALS)));
    out.println("]);");
    out.println();
    List<String> copies = new ArrayList<>();
    out.println("/// Code points referenced by `T` (text) and `N` (row) offsets, without `COPIES`.");
    out.println("pub(super) static POOL: &str = " + rustString(compress(POOL.toString(), copies), 64) + ";");
    out.println();
    out.println("/// Copies of earlier `POOL` text: (pool offset, source offset, length) in code points.");
    out.println("pub(super) static COPIES: [(u32, u32, u32); " + copies.size() + "] = [");
    out.print(rows(copies));
    out.println("];");
    out.println();
    if (gbRanges != null) {
      out.print(gbRanges);
    }
    out.flush();
    Files.writeString(Path.of(args[0]), buf.toString(), StandardCharsets.UTF_8);
  }
}
