/**
 * @name Number of recent authors
 * @description Number of distinct authors that have recently made changes
 * @kind treemap
 * @id py/historical-number-of-recent-authors
 * @treemap.warnOn highValues
 * @metricType file
 * @metricAggregate avg min max
 */
deprecated module;

import python
import external.VCS

from ModuleMetrics m
where exists(m.getNumberOfLinesOfCode())
select m,
  count(Author author |
    exists(Commit e |
      e = author.getACommit() and
      m.getFile() = e.getAnAffectedFile() and
      e.daysToNow() <= 180 and
      not artificialChange(e)
    )
  )
