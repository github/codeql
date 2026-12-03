import unified

from ClassLikeElement element
where element.getQualifiedName() = "" or element.getQualifiedName() = "ModelOnly"
select element.getQualifiedName()
