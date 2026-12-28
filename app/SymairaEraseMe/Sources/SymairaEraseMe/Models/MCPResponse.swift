import Foundation

// MARK: - JSON-RPC 2.0 Envelope

/// Top-level JSON-RPC 2.0 response from the MCP server.
struct JSONRPCResponse: Codable, Sendable {
    let jsonrpc: String
    let result: JSONRPCResult?
    let error: JSONRPCError?
    let id: Int
}

struct JSONRPCResult: Codable, Sendable {
    let content: [MCPContent]
}

struct MCPContent: Codable, Sendable {
    let type: String
    let text: String
}

struct JSONRPCError: Codable, LocalizedError, Sendable {
    let code: Int
    let message: String

    var errorDescription: String? { message }
}

/// JSON-RPC 2.0 request body.
struct JSONRPCRequest: Codable, Sendable {
    let jsonrpc: String
    let method: String
    let params: [String: AnyCodable]
    let id: Int
}

// MARK: - MCP Tool Call Envelope

/// The inner payload spread across CliResult.to_json().
/// Keys are spread at top level — we capture them dynamically.
struct MCPCallResult: Codable, Sendable {
    let success: Bool?
    let message: String?
    let error: String?

    // Dynamic data keys are decoded via a dictionary wrapper
    let raw: [String: AnyCodable]

    enum CodingKeys: String, CodingKey {
        case success, message, error
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: DynamicKey.self)
        // Decode known fields
        success = try container.decodeIfPresent(Bool.self, forKey: DynamicKey(stringValue: "success"))
        message = try container.decodeIfPresent(String.self, forKey: DynamicKey(stringValue: "message"))
        error = try container.decodeIfPresent(String.self, forKey: DynamicKey(stringValue: "error"))
        // Capture everything as raw
        var dict: [String: AnyCodable] = [:]
        for key in container.allKeys {
            dict[key.stringValue] = try container.decode(AnyCodable.self, forKey: key)
        }
        raw = dict
    }
}

// MARK: - Dynamic Coding Support

/// A CodingKey that accepts any string.
struct DynamicKey: CodingKey {
    var stringValue: String
    var intValue: Int?

    init(stringValue: String) {
        self.stringValue = stringValue
    }

    init(intValue: Int) {
        self.stringValue = "\(intValue)"
        self.intValue = intValue
    }
}

/// Type-erased Codable wrapper for JSON values.
///
/// `@unchecked Sendable` is safe here (#1393): `value` is a `let` that only
/// ever holds immutable JSON values (`NSNull`, `Bool`, `Int`, `Double`,
/// `String`, or arrays and string-keyed dictionaries of those), all of which
/// are value types or the immutable `NSNull` singleton. Nothing mutates it
/// after decoding.
struct AnyCodable: Codable, @unchecked Sendable {
    let value: Any

    init(_ value: Any) {
        self.value = value
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.singleValueContainer()
        if container.decodeNil() {
            value = NSNull()
        } else if let bool = try? container.decode(Bool.self) {
            value = bool
        } else if let int = try? container.decode(Int.self) {
            value = int
        } else if let double = try? container.decode(Double.self) {
            value = double
        } else if let string = try? container.decode(String.self) {
            value = string
        } else if let array = try? container.decode([AnyCodable].self) {
            value = array.map(\.value)
        } else if let dict = try? container.decode([String: AnyCodable].self) {
            value = dict.mapValues(\.value)
        } else {
            throw DecodingError.dataCorruptedError(
                in: container, debugDescription: "Unsupported AnyCodable type")
        }
    }

    func encode(to encoder: Encoder) throws {
        var container = encoder.singleValueContainer()
        switch value {
        case is NSNull:
            try container.encodeNil()
        case let bool as Bool:
            try container.encode(bool)
        case let int as Int:
            try container.encode(int)
        case let double as Double:
            try container.encode(double)
        case let string as String:
            try container.encode(string)
        case let array as [Any]:
            try container.encode(array.map { AnyCodable($0) })
        case let dict as [String: Any]:
            try container.encode(dict.mapValues { AnyCodable($0) })
        default:
            try container.encodeNil()
        }
    }
}

// MARK: - MCPClient Errors

enum MCPClientError: LocalizedError {
    case serverUnreachable(String)
    /// HTTP 401: the server is running but rejected the app's token.
    case unauthorized
    case jsonRPCError(JSONRPCError)
    case toolCallFailed(String)
    case decodingError(String)
    case invalidResponse(String)

    var errorDescription: String? {
        switch self {
        case .serverUnreachable(let msg):
            return String(format: L("Server unreachable: %@"), msg)
        case .unauthorized:
            return L("Server rejected the request: the Data Directory does not match the server's token directory.")
        case .jsonRPCError(let err):
            // Several pages need the identity profile. Settings explains why it
            // cannot be read and what to do.
            if IdentityStore.advice(for: err.message) != nil {
                return L("Your saved details cannot be read. Settings shows why.")
            }
            return String(format: L("JSON-RPC error %d: %@"), err.code, err.message)
        case .toolCallFailed(let msg):
            return String(format: L("Tool call failed: %@"), msg)
        case .decodingError(let msg):
            return String(format: L("Decoding error: %@"), msg)
        case .invalidResponse(let msg):
            return String(format: L("Invalid response: %@"), msg)
        }
    }
}
