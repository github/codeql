import unified

predicate relevantElement(string name, string memberName) {
  exists(ClassLikeElement element, Member member |
    element.getQualifiedName() = "ModelOnly" and
    member = element.getAMember() and
    member.getNameNode().getValue() = "extensionMember"
  |
    name = element.getQualifiedName() and
    memberName = member.getNameNode().getValue()
  )
  or
  exists(ClassLikeElement element |
    element.getQualifiedName() = "" and
    name = "(empty root)" and
    memberName = ""
  )
  or
  exists(ClassLikeElement element, ClassLikeDeclaration nested |
    element.getQualifiedName() = "ModelOnly.Nested" and
    nested.getName() = "Nested" and
    element.asClassLikeDeclaration() = nested and
    count(ClassLikeElement other | other.getQualifiedName() = "ModelOnly.Nested") = 1 and
    name = element.getQualifiedName() and
    memberName = ""
  )
}

from string name, string memberName
where relevantElement(name, memberName)
select name, memberName
