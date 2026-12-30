/**
 * @name Types containing unmanaged code
 * @description Counts the number of "extern" methods, implemented by unmanaged code, per class.
 * @kind treemap
 * @treemap.warnOn highValues
 * @metricType reftype
 * @metricAggregate sum
 * @tags reliability
 * @id cs/externs-per-type
 */

import csharp
import semmle.code.csharp.frameworks.system.runtime.InteropServices

from Class c, UnmanagedMethod m
where m.getDeclaringType() = c
select c, 1
