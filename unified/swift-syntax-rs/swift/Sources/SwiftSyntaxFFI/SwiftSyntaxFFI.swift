import SwiftOperators
import SwiftParser

// `@_spi(RawSyntax)` exposes child field names and raw token spellings.
@_spi(RawSyntax) import SwiftSyntax

#if canImport(Glibc)
    import Glibc
#elseif canImport(Darwin)
    import Darwin
#endif

/// Return the UTF-8 byte offset of the start of every physical source line.
///
/// Deriving this from `SourceLocationConverter.sourceLines` keeps newline
/// handling exactly aligned with swift-syntax (`\n`, `\r`, and `\r\n`).
private func lineStarts(_ converter: SourceLocationConverter) -> [Int] {
    var result: [Int] = []
    var offset = 0
    for line in converter.sourceLines {
        result.append(offset)
        offset += line.utf8.count
    }
    return result
}

private let maximumSerializationDepth = 2048

private struct SerializationDepthError: Error, CustomStringConvertible {
    var description: String {
        "syntax tree exceeds maximum serialization depth (\(maximumSerializationDepth))"
    }
}

/// Fold the flat operator sequences in `tree` into structured binary/ternary
/// expressions, using operator precedence.
///
/// Swift's grammar does not encode operator precedence: an expression like
/// `a + b * c` is parsed as a flat `SequenceExpr` (a list of operands and
/// operators). Resolving it into a precedence-correct tree requires knowing the
/// operators' precedence groups, which live in declarations rather than the
/// grammar. We fold using two sources of operator definitions:
///
///   * `OperatorTable.standardOperators` — the Swift standard library's
///     operators (a built-in approximation), and
///   * the operator / precedence-group declarations in *this* file
///     (via `addSourceFile`).
///
/// Operators from anywhere else (e.g. imported from another module) are
/// unknown to us. Rather than guess their precedence — which would silently
/// produce an incorrectly-structured tree — we fold each top-level sequence
/// *independently* and leave any sequence containing an unknown operator as a
/// flat `SequenceExpr`. Downstream can treat such a sequence as unsupported.
/// This keeps folding correct for the operators we do know while isolating the
/// rest per sequence, so one exotic operator doesn't block folding elsewhere.
private func foldOperators(in tree: SourceFileSyntax) -> Syntax {
    var operators = OperatorTable.standardOperators
    // Register operators and precedence groups declared in this file. Swallow
    // errors (e.g. a redeclaration of a standard operator): keep whatever we
    // can and carry on.
    operators.addSourceFile(tree, errorHandler: { _ in })
    return PerSequenceFolder(operators: operators).rewrite(tree)
}

/// A `SyntaxRewriter` that folds each `SequenceExpr` on its own, leaving
/// sequences it cannot fold (because they use an operator we don't know) flat.
///
/// This is deliberately more conservative than `OperatorTable.foldAll`, which
/// is all-or-nothing: with a throwing error handler a single unknown operator
/// aborts folding for the *entire* tree, while with a non-throwing handler
/// unknown operators are folded *arbitrarily* (left-associatively), silently
/// producing a wrong tree. Folding each sequence with a throwing handler and
/// catching the error gives us per-sequence isolation instead.
private final class PerSequenceFolder: SyntaxRewriter {
    private let operators: OperatorTable

    init(operators: OperatorTable) {
        self.operators = operators
        super.init()
    }

    override func visit(_ node: SequenceExprSyntax) -> ExprSyntax {
        // Fold any nested sequences first (bottom-up), so that an unfoldable
        // outer sequence still keeps its foldable inner sequences folded.
        let inner = super.visit(node).as(SequenceExprSyntax.self)!
        do {
            // The default error handler throws on the first unknown operator or
            // incomparable-precedence pair.
            return try operators.foldSingle(inner)
        } catch {
            // Leave this sequence flat; it uses an operator we don't know.
            return ExprSyntax(inner)
        }
    }
}

/// Write directly to stderr without Foundation, whose output APIs would pull ICU into static builds.
private func writeToStandardError(_ message: String) {
    message.withCString { start in
        var pointer = UnsafeRawPointer(start)
        let end = pointer.advanced(by: strlen(start))
        while pointer != end {
            let written = write(STDERR_FILENO, pointer, end - pointer)
            if written <= 0 {
                return
            }
            pointer = pointer.advanced(by: written)
        }
    }
}

private let hexDigits = Array("0123456789abcdef".utf8)

private func appendJSONString(_ string: String, to output: inout [UInt8]) {
    output.append(UInt8(ascii: "\""))
    for byte in string.utf8 {
        switch byte {
        case 0x08:
            output.append(contentsOf: "\\b".utf8)
        case 0x09:
            output.append(contentsOf: "\\t".utf8)
        case 0x0a:
            output.append(contentsOf: "\\n".utf8)
        case 0x0c:
            output.append(contentsOf: "\\f".utf8)
        case 0x0d:
            output.append(contentsOf: "\\r".utf8)
        case 0x22:
            output.append(contentsOf: "\\\"".utf8)
        case 0x2f:
            output.append(contentsOf: "\\/".utf8)
        case 0x5c:
            output.append(contentsOf: "\\\\".utf8)
        case 0x00...0x1f:
            output.append(contentsOf: "\\u00".utf8)
            output.append(hexDigits[Int(byte >> 4)])
            output.append(hexDigits[Int(byte & 0x0f)])
        default:
            output.append(byte)
        }
    }
    output.append(UInt8(ascii: "\""))
}

/// Stream the tree directly to UTF-8, without an intermediate Any/dictionary
/// tree. Keys remain sorted for byte-for-byte compatibility with earlier dumps.
private struct SyntaxJSONWriter {
    var bytes: [UInt8] = []

    // Layout indices include absent optional children. Cache by that index,
    // not by the child's ordinal among the present/source-accurate children.
    // Keeping this cache per parse also avoids shared mutable state in the FFI.
    private var fieldNames: [SyntaxKind: [SyntaxChildrenIndex: String]] = [:]
    private var kindNames: [SyntaxKind: String] = [:]
    private struct TokenKey: Hashable {
        let kind: RawTokenKind
        let text: SyntaxText
    }

    // SyntaxText compares bytes, unlike String's Unicode canonical equality.
    // Its storage is borrowed from the tree and must not outlive it.
    private var tokenNames: [TokenKey: String] = [:]

    private mutating func kindName(_ kind: SyntaxKind) -> String {
        if let name = kindNames[kind] {
            return name
        }
        let name = "\(kind)"
        kindNames[kind] = name
        return name
    }

    private mutating func tokenName(_ token: TokenSyntax) -> String {
        let key = TokenKey(kind: token.rawTokenKind, text: token.rawText)
        if let name = tokenNames[key] {
            return name
        }
        let name = "\(token.tokenKind)"
        tokenNames[key] = name
        return name
    }

    mutating func appendTrivia(_ trivia: Trivia, startingAt start: AbsolutePosition, key: String) {
        var offset = start.utf8Offset
        var first = true
        for piece in trivia {
            let length = piece.sourceLength.utf8Length
            let kind: String
            let text: String
            switch piece {
            case .lineComment(let value):
                (kind, text) = ("lineComment", value)
            case .blockComment(let value):
                (kind, text) = ("blockComment", value)
            case .docLineComment(let value):
                (kind, text) = ("docLineComment", value)
            case .docBlockComment(let value):
                (kind, text) = ("docBlockComment", value)
            case .unexpectedText(let value):
                (kind, text) = ("unexpectedText", value)
            default:
                offset += length
                continue
            }
            if first {
                bytes.append(UInt8(ascii: ","))
                appendJSONString(key, to: &bytes)
                bytes.append(contentsOf: ":[".utf8)
                first = false
            } else {
                bytes.append(UInt8(ascii: ","))
            }
            bytes.append(contentsOf: "{\"$end\":".utf8)
            bytes.append(contentsOf: String(offset + length).utf8)
            bytes.append(contentsOf: ",\"$pos\":".utf8)
            bytes.append(contentsOf: String(offset).utf8)
            bytes.append(contentsOf: ",\"kind\":".utf8)
            appendJSONString(kind, to: &bytes)
            bytes.append(contentsOf: ",\"text\":".utf8)
            appendJSONString(text, to: &bytes)
            bytes.append(UInt8(ascii: "}"))
            offset += length
        }
        if !first {
            bytes.append(UInt8(ascii: "]"))
        }
    }

    mutating func append(_ node: Syntax, depth: Int = 1, lineStarts: [Int]? = nil) throws {
        if depth > maximumSerializationDepth {
            throw SerializationDepthError()
        }
        let children = node.children(viewMode: .sourceAccurate)
        if node.kind.isSyntaxCollection {
            bytes.append(UInt8(ascii: "["))
            for (index, child) in children.enumerated() {
                if index != 0 {
                    bytes.append(UInt8(ascii: ","))
                }
                try append(child, depth: depth + 1)
            }
            bytes.append(UInt8(ascii: "]"))
            return
        }

        bytes.append(contentsOf: "{\"$end\":".utf8)
        bytes.append(contentsOf: String(node.endPositionBeforeTrailingTrivia.utf8Offset).utf8)
        if let lineStarts {
            bytes.append(contentsOf: ",\"$lineStarts\":[".utf8)
            for (index, offset) in lineStarts.enumerated() {
                if index != 0 {
                    bytes.append(UInt8(ascii: ","))
                }
                bytes.append(contentsOf: String(offset).utf8)
            }
            bytes.append(UInt8(ascii: "]"))
        }
        // representedLiteralValue intentionally omits integers outside Int's range.
        var literal: String?
        if let value = node.as(IntegerLiteralExprSyntax.self)?.representedLiteralValue {
            literal = String(value)
        } else if let value = node.as(FloatLiteralExprSyntax.self)?.representedLiteralValue {
            let text = String(value)
            literal =
                value == .infinity
                ? "Infinity"
                : (text.hasSuffix(".0") ? String(text.dropLast(2)) : text)
        }
        if let literal {
            bytes.append(contentsOf: ",\"$literalValue\":".utf8)
            appendJSONString(literal, to: &bytes)
        }
        bytes.append(contentsOf: ",\"$pos\":".utf8)
        bytes.append(contentsOf: String(node.positionAfterSkippingLeadingTrivia.utf8Offset).utf8)

        if let token = node.as(TokenSyntax.self) {
            bytes.append(contentsOf: ",\"kind\":\"token\"".utf8)
            appendTrivia(token.leadingTrivia, startingAt: token.position, key: "leadingTrivia")
            bytes.append(contentsOf: ",\"text\":".utf8)
            appendJSONString(token.text, to: &bytes)
            bytes.append(contentsOf: ",\"tokenKind\":".utf8)
            let name = tokenName(token)
            appendJSONString(name, to: &bytes)
            appendTrivia(
                token.trailingTrivia,
                startingAt: token.endPositionBeforeTrailingTrivia,
                key: "trailingTrivia")
            bytes.append(UInt8(ascii: "}"))
            return
        }

        var fields: [(String, Syntax)] = []
        var unnamed = 0
        for child in children {
            let index = children.index(of: child)!
            let name: String
            if let cached = fieldNames[node.kind]?[index] {
                name = cached
            } else if let keyPath = child.keyPathInParent, let resolved = childName(keyPath) {
                name = resolved
                fieldNames[node.kind, default: [:]][index] = name
            } else {
                name = "child\(unnamed)"
                unnamed += 1
            }
            fields.append((name, child))
        }
        fields.sort { $0.0 < $1.0 }
        let kind = kindName(node.kind)
        var emittedKind = false
        for (name, child) in fields {
            if !emittedKind && name > "kind" {
                bytes.append(contentsOf: ",\"kind\":".utf8)
                appendJSONString(kind, to: &bytes)
                emittedKind = true
            }
            bytes.append(UInt8(ascii: ","))
            appendJSONString(name, to: &bytes)
            bytes.append(UInt8(ascii: ":"))
            try append(child, depth: depth + 1)
        }
        if !emittedKind {
            bytes.append(contentsOf: ",\"kind\":".utf8)
            appendJSONString(kind, to: &bytes)
        }
        bytes.append(UInt8(ascii: "}"))
    }
}

/// Parse the given UTF-8 Swift source buffer and return a heap-allocated,
/// NUL-terminated JSON representation of the syntax tree.
///
/// The returned pointer is owned by the caller and MUST be released with
/// `ssr_string_free`. Returns `nil` on failure.
@_cdecl("ssr_parse_json")
public func ssr_parse_json(
    _ source: UnsafePointer<UInt8>?,
    _ sourceLength: Int
) -> UnsafeMutablePointer<CChar>? {
    guard sourceLength >= 0, source != nil || sourceLength == 0 else { return nil }
    let sourceBytes = UnsafeBufferPointer(start: source, count: sourceLength)
    let code = String(decoding: sourceBytes, as: UTF8.self)
    let tree = Parser.parse(source: code)
    // Fold operator sequences before serializing. Source positions are
    // preserved by folding (the same tokens, in the same places), so a
    // converter built from the original tree maps the folded tree correctly.
    let folded = foldOperators(in: tree)
    let converter = SourceLocationConverter(fileName: "<input>", tree: tree)
    return withExtendedLifetime(folded) {
        var writer = SyntaxJSONWriter()
        writer.bytes.reserveCapacity(sourceLength)
        do {
            try writer.append(folded, lineStarts: lineStarts(converter))
        } catch {
            writeToStandardError("SwiftSyntaxFFI: JSON serialization failed: \(error)\n")
            return nil
        }
        writer.bytes.append(0)
        return writer.bytes.withUnsafeBufferPointer { buffer in
            guard let result = malloc(buffer.count) else { return nil }
            result.copyMemory(from: buffer.baseAddress!, byteCount: buffer.count)
            return result.assumingMemoryBound(to: CChar.self)
        }
    }
}

/// Free a string previously returned by this library.
@_cdecl("ssr_string_free")
public func ssr_string_free(_ ptr: UnsafeMutablePointer<CChar>?) {
    free(ptr)
}
