package com.github.codeql.utils.versions

import com.github.codeql.utils.CallableReference
import org.jetbrains.kotlin.ir.expressions.IrExpression

fun IrExpression.asRichCallableReference(): CallableReference? = null
