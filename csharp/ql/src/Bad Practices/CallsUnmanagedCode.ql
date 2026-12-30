/**
 * @name Calls to unmanaged code
 * @description Finds calls to "extern" methods (which are implemented by unmanaged code).
 * @kind problem
 * @problem.severity recommendation
 * @precision high
 * @id cs/call-to-unmanaged-code
 * @tags quality
 *       reliability
 *       correctness
 */

import csharp
import semmle.code.csharp.frameworks.system.runtime.InteropServices

from Class c, UnmanagedMethod m, MethodCall call
where
  m.getDeclaringType() = c and
  call.getTarget() = m
select call, "Replace this call with a call to managed code if possible."
