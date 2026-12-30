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
