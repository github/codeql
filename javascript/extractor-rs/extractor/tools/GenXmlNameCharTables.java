import com.ctc.wstx.util.XmlChars;
public class GenXmlNameCharTables {
  interface P { boolean t(char c); }
  static void dump(String name, P p) {
    StringBuilder sb = new StringBuilder();
    sb.append("const ").append(name).append(": &[(u16, u16)] = &[\n");
    int start = -1;
    for (int i = 0; i <= 0x10000; i++) {
      boolean in = i < 0x10000 && p.t((char) i);
      if (in && start < 0) start = i;
      if (!in && start >= 0) { sb.append(String.format("    (0x%04X, 0x%04X),\n", start, i - 1)); start = -1; }
    }
    sb.append("];\n");
    System.out.print(sb);
  }
  public static void main(String[] a) {
    dump("XML10_NAME_START", c -> c > 0x7A && XmlChars.is10NameStartChar(c));
    dump("XML10_NAME", c -> c > 0x7A && XmlChars.is10NameChar(c));
    dump("XML11_NAME_START", c -> c > 0x7A && XmlChars.is11NameStartChar(c));
    dump("XML11_NAME", c -> c > 0x7A && XmlChars.is11NameChar(c));
  }
}
