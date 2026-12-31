import Foundation

public enum WordStatus: String, Codable, Sendable { case new, learning, known }
public struct Reading: Codable, Sendable, Equatable {
    public let word: String
    public let meaning: String
    public let status: WordStatus

    public init(word: String, meaning: String, status: WordStatus) {
        self.word = word
        self.meaning = meaning
        self.status = status
    }
}

public enum WordsError: Error, Equatable {
    case conflict, unavailable, rejected, denied
    /// Only connectivity failures and transient upstream responses permit an offline hint.
    case upstreamUnavailable
}

/// Wire representation shared by tap previews and their saves. Offsets count UTF-16 units.
public struct Selection: Encodable, Sendable, Equatable {
    public let lang, term, sentence: String
    public let start: Int
    public let translation: String?
    public private(set) var status: WordStatus?
    public private(set) var at: Int64?
    public private(set) var expectedWord, expectedMeaning: String?

    public init?(lang: String, term: String, sentence: String, start: Int, translation: String? = nil) {
        let units = sentence.utf16
        guard !lang.isEmpty, !term.isEmpty, term.unicodeScalars.count <= 100,
              term.rangeOfCharacter(from: .controlCharacters.union(CharacterSet(charactersIn: "【】"))) == nil,
              term == term.trimmingCharacters(in: .whitespacesAndNewlines),
              start >= 0, start <= units.count, sentence.unicodeScalars.count <= 1200,
              (translation?.unicodeScalars.count ?? 0) <= 1200,
              units.dropFirst(start).starts(with: term.utf16) else { return nil }
        self.lang = lang
        self.term = term
        self.sentence = sentence
        self.start = start
        self.translation = translation
    }

    public func saving(_ status: WordStatus, expected: Reading, at: Int64? = nil) -> Self {
        var copy = self
        copy.status = status
        copy.expectedWord = expected.word
        copy.expectedMeaning = expected.meaning
        copy.at = at
        return copy
    }

    /// Mirror selection::selected so the snippet mark and preview share a service cache key.
    public init?(lang: String, passage: String, range: NSRange) {
        guard let r = Range(range, in: passage) else { return nil }
        let edges = CharacterSet(charactersIn: ".?!。？！…\r\n؟।")
        let text = String(passage[r])
        guard !text.isEmpty, text.unicodeScalars.count <= 64,
              text.rangeOfCharacter(from: edges) == nil else { return nil }
        func compact(_ s: String) -> String { s.split(whereSeparator: \.isWhitespace).joined(separator: " ") }
        let term = compact(text)
        let prefix = String(passage[..<r.lowerBound]).components(separatedBy: edges).last ?? ""
        let rest = String(passage[r.upperBound...])
        let suffix = rest.rangeOfCharacter(from: edges).map { String(rest[..<$0.upperBound]) } ?? rest
        let left = compact(prefix) + (prefix.last?.isWhitespace == true ? " " : "")
        let right = (suffix.first?.isWhitespace == true ? " " : "") + compact(suffix)
        let budget = 360 - term.unicodeScalars.count
        let keep = max(budget / 2, budget - right.unicodeScalars.count)
        let before = String(left.unicodeScalars.suffix(keep).drop(while: { $0.properties.isWhitespace }))
        let after = String(right.unicodeScalars.prefix(budget - before.unicodeScalars.count))
        let sentence = (before + term + after).trimmingCharacters(in: .whitespacesAndNewlines)
        func key(_ s: String) -> String {
            String(s.precomposedStringWithCanonicalMapping.lowercased().unicodeScalars.filter(CharacterSet.alphanumerics.contains))
        }
        let isolated = key(sentence) == key(term)
        self.init(lang: lang, term: term, sentence: isolated ? term : sentence, start: isolated ? 0 : before.utf16.count)
    }

    public func send(to server: URL, using session: URLSession) async throws -> Reading {
        var request = URLRequest(url: server.appending(path: "review/selection"),
            cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 45)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(self)
        let data: Data, response: URLResponse
        do {
            (data, response) = try await session.data(for: request)
        } catch let error as URLError {
            try Task.checkCancellation()
            switch error.code {
            case .timedOut, .cannotFindHost, .cannotConnectToHost, .networkConnectionLost,
                 .dnsLookupFailed, .notConnectedToInternet:
                throw WordsError.upstreamUnavailable
            case .userAuthenticationRequired, .noPermissionsToReadFile, .dataNotAllowed,
                 .internationalRoamingOff, .appTransportSecurityRequiresSecureConnection:
                throw WordsError.denied
            default:
                throw error
            }
        }
        try Task.checkCancellation()
        switch (response as? HTTPURLResponse)?.statusCode ?? 0 {
        case 409: throw WordsError.conflict
        case 400, 422: throw WordsError.rejected
        case 401, 403, 407, 451: throw WordsError.denied
        case 408, 429, 500...599: throw WordsError.upstreamUnavailable
        case 200: break
        default: throw WordsError.unavailable
        }
        let reading = try JSONDecoder().decode(Reading.self, from: data)
        guard !reading.word.isEmpty, !reading.meaning.isEmpty else { throw WordsError.unavailable }
        if let expectedWord, expectedWord != reading.word || expectedMeaning != reading.meaning {
            throw WordsError.conflict
        }
        return reading
    }
}
