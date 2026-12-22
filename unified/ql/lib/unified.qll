/**
 * Provides classes for working with the AST, as well as files and locations.
 */

import codeql.Locations
import codeql.files.FileSystem
import codeql.unified.internal.Ast::UnifiedFinal
import codeql.unified.internal.AstExtra::Public
import codeql.unified.internal.ClassLikeElement
import codeql.unified.internal.ControlFlowGraph::Public
import codeql.unified.internal.NameBinding::Public
import codeql.unified.internal.controlflow.Guards::Public
import codeql.unified.internal.dataflow.DataFlowPublic
import codeql.unified.internal.FlowSources
import codeql.unified.internal.dataflow.LocalSsa::SsaPublic
import codeql.unified.internal.mad.LegacyMaD::Public
