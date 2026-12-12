/**
 * @name Unmanaged code
 * @description Finds "extern" methods, implemented by unmanaged code.
 * @kind problem
 * @problem.severity recommendation
 * @precision high
 * @id cs/unmanaged-code
 * @tags quality
 *       reliability
 *       correctness
 */

import csharp
import semmle.code.csharp.frameworks.system.runtime.InteropServices

from Class c, UnmanagedMethod m
where m.getDeclaringType() = c
select m, "Minimise the use of unmanaged code."
