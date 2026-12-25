import rust

query predicate attribute_macros(Item i, int index, Item expanded) {
  i.fromSource() and expanded = i.getAttributeMacroExpansion().getItem(index)
}
