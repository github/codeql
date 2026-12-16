/**
 * @name AnnotationPresent check
 * @description If an annotation has not been annotated with a 'RUNTIME' retention policy, checking
 *              for its presence at runtime is not possible.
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
  m.getDeclaringType().getAnAncestor().hasQualifiedName("java.lang.reflect", "AnnotatedElement") and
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
select c, "Call to " + m.getName() + " with an annotation that is not retained at runtime."
