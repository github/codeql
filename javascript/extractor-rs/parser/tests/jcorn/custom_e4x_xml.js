// E4X XML literals with comments, processing instructions and CDATA (synthetic).
<?xml version="1.0"?>
var doc = <root>
  <!-- a comment -->
  <?pi data?>
  <item id="1">text<![CDATA[<raw> & data]]>more</item>
  <!---->
  <empty/>
</root>;
var list = <><a/><b>{doc.item.@id}</b></>;
