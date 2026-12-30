import go

from GenericFunctionInstantiationExpr inst, Method method, TypeParamType typeParam
where
  inst.getBase().(SelectorExpr).refersTo(method) and
  typeParam.getParent() = method
select inst, method.getQualifiedName(), inst.getTypeArgument(0), typeParam.getParamName(),
  typeParam.getConstraint().pp()
