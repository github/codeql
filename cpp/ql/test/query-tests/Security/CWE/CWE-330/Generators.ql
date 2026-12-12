import cpp
import semmle.code.cpp.security.RandomNumberGeneration

from RandomNumberGeneration generator, boolean secure
where if generator.isCryptographicallySecure() then secure = true else secure = false
select generator, generator.getGeneratorName(), generator.getOutputNode(), secure
