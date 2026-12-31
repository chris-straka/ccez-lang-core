import Foundation
import Testing
import WordsClient

@Test func repeatedTermKeepsItsOwnOffsetAndReading() throws {
    let text = "Avant. 🌿 Je me sens bien dans ce sens. Après."
    let first = try #require(Selection(lang: "fr", passage: text, range: (text as NSString).range(of: "sens")))
    let last = try #require(Selection(lang: "fr", passage: text, range: (text as NSString).range(of: "sens", options: .backwards)))
    #expect(first.start == 9)
    #expect(last.start > first.start)
    #expect(first.sentence == "🌿 Je me sens bien dans ce sens.")
    #expect(first.status == nil)
    let edit = first.saving(.learning, expected: Reading(word: "se sentir", meaning: "feel", status: .new))
    #expect(edit.expectedWord == "se sentir")
    #expect(edit.expectedMeaning == "feel")
    #expect(edit.status == .learning)
    #expect(first.expectedWord == nil)
    #expect(Selection(lang: "fr", term: "sens", sentence: first.sentence, start: 8) == nil)
}

@Test func clipsLongSnippetsAndKeepsSelectedText() throws {
    let text = String(repeating: "béton ", count: 170) + "béton"
    let last = try #require(Selection(lang: "fr", passage: text, range: (text as NSString).range(of: "béton", options: .backwards)))
    #expect(last.sentence.unicodeScalars.count <= 360)
    #expect(last.start + last.term.utf16.count == last.sentence.utf16.count)
}

private final class Fixture: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func stopLoading() {}
    override func startLoading() {
        let url = request.url!
        let code = Int(url.pathComponents[1])!
        if code < 0 {
            client?.urlProtocol(self, didFailWithError: URLError(URLError.Code(rawValue: code)))
            return
        }
        let response = HTTPURLResponse(url: url, statusCode: code, httpVersion: nil, headerFields: nil)!
        client?.urlProtocol(self, didReceive: response, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: Data(#"{"word":"","meaning":"","status":"new"}"#.utf8))
        client?.urlProtocolDidFinishLoading(self)
    }
}

@Test func onlyConnectivityAndUpstreamFailuresPermitHints() async throws {
    let config = URLSessionConfiguration.ephemeral
    config.protocolClasses = [Fixture.self]
    let session = URLSession(configuration: config)
    defer { session.invalidateAndCancel() }
    let selection = try #require(Selection(lang: "fr", term: "sens", sentence: "Je me sens bien.", start: 6))
    let cases: [(Int, WordsError)] = [
        (408, .upstreamUnavailable), (429, .upstreamUnavailable), (500, .upstreamUnavailable),
        (503, .upstreamUnavailable), (599, .upstreamUnavailable),
        (URLError.notConnectedToInternet.rawValue, .upstreamUnavailable),
        (URLError.cannotConnectToHost.rawValue, .upstreamUnavailable),
        (URLError.timedOut.rawValue, .upstreamUnavailable),
        (400, .rejected), (401, .denied), (403, .denied), (409, .conflict), (422, .rejected),
        (URLError.dataNotAllowed.rawValue, .denied), (404, .unavailable), (200, .unavailable),
    ]
    for (code, expected) in cases {
        let url = URL(string: "https://fixture.invalid/\(code)")!
        await #expect(throws: expected) {
            _ = try await selection.send(to: url, using: session)
        }
    }
    for code in [URLError.cancelled, URLError.serverCertificateUntrusted] {
        let url = URL(string: "https://fixture.invalid/\(code.rawValue)")!
        await #expect(throws: URLError.self) {
            _ = try await selection.send(to: url, using: session)
        }
    }
}
