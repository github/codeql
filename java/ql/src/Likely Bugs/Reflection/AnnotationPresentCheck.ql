/**
 * @name Ineffective runtime annotation lookup
 * @description Looking up an annotation that is not retained at runtime can cause reflection
 *              to miss annotations that are present in the source code.
 * @kind problem
 * @problem.severity error
 * @precision medium
 * @id java/ineffective-annotation-present-check
 * @tags quality
 *       reliability
 *       correctness
 */

import java

from MethodCall c, Method m, ParameterizedClass p, AnnotationType t
where
  c.getMethod() = m and
  m.getDeclaringType()
      .getSourceDeclaration()
      .getASourceSupertype*()
      .hasQualifiedName("java.lang.reflect", "AnnotatedElement") and
  m.getNumberOfParameters() = 1 and
  m.getParameter(0).getType() instanceof TypeClass and
  c.getArgument(0).getType() = p and
  p.getATypeArgument() = t and
  t.getRetentionPolicy() != "RUNTIME" and
  (
    m.hasName(["isAnnotationPresent", "getAnnotation", "getDeclaredAnnotation"])
    or
    // The ByType methods also find annotations through a runtime-visible container.
    m.hasName(["getAnnotationsByType", "getDeclaredAnnotationsByType"]) and
    not t.getContainingAnnotationType().getRetentionPolicy() = "RUNTIME"
  )
select c, "Call to '" + m.getName() + "' with annotation $@, which is not retained at runtime.", t,
  t.getName()
