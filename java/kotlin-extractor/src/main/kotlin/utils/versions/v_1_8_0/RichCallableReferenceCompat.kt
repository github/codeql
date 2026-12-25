package com.github.codeql.utils.versions

import com.github.codeql.FileLogger
import com.github.codeql.utils.CallableReference
import org.jetbrains.kotlin.ir.expressions.IrExpression

@Suppress("UNUSED_PARAMETER")
fun IrExpression.withRichCallableReference(
    logger: FileLogger,
    extract: (CallableReference) -> Unit
): Boolean = false
