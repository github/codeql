package com.github.codeql.utils.versions

import com.github.codeql.utils.RichCallableReference
import org.jetbrains.kotlin.ir.expressions.IrExpression

fun IrExpression.asRichCallableReference(): RichCallableReference? = null
