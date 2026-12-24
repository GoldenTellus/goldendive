import XCTest
@testable import GoldendiveNativeCore

final class LineFramerTests: XCTestCase {
    func testSplitsLinesAcrossChunksAndFinish() {
        var framer = LineFramer()
        XCTAssertEqual(framer.feed(Array("one\ntw".utf8)), [.line(Data("one".utf8))])
        XCTAssertEqual(
            framer.feed(Array("o\n\nthree".utf8)),
            [.line(Data("two".utf8)), .line(Data())]
        )
        XCTAssertEqual(framer.finish(), [.line(Data("three".utf8))])
        XCTAssertEqual(framer.finish(), [])
    }

    func testExactLimitAcceptedAndOneByteOverRejected() {
        var framer = LineFramer(maxLineBytes: 5)
        XCTAssertEqual(framer.feed(Array("12345\n".utf8)), [.line(Data("12345".utf8))])
        XCTAssertEqual(
            framer.feed(Array("123456\nok\n".utf8)),
            [.oversized, .line(Data("ok".utf8))]
        )
    }

    func testOversizedLineSpanningChunksReportedOnceAndRecovers() {
        var framer = LineFramer(maxLineBytes: 4)
        XCTAssertEqual(framer.feed(Array("abc".utf8)), [])
        XCTAssertEqual(framer.feed(Array("defgh".utf8)), [])
        XCTAssertEqual(
            framer.feed(Array("ij\nxyz\n".utf8)),
            [.oversized, .line(Data("xyz".utf8))]
        )
    }

    func testOversizedAtEOFReportedOnce() {
        var framer = LineFramer(maxLineBytes: 3)
        XCTAssertEqual(framer.feed(Array("1234".utf8)), [])
        XCTAssertEqual(framer.finish(), [.oversized])
        XCTAssertEqual(framer.finish(), [])
    }

    func testEmptyLinesAndCRLFPreserved() {
        var framer = LineFramer(maxLineBytes: 8)
        XCTAssertEqual(
            framer.feed(Array("\n\r\n".utf8)),
            [.line(Data()), .line(Data("\r".utf8))]
        )
        XCTAssertEqual(framer.finish(), [])
    }

    func testReaderReadsFileToEOF() throws {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("goldendive-line-tests-\(UUID().uuidString)")
        try Data("a\nb".utf8).write(to: url)
        defer { try? FileManager.default.removeItem(at: url) }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let reader = LineReader(handle: handle, chunkSize: 1)
        XCTAssertEqual(reader.next(), .line(Data("a".utf8)))
        XCTAssertEqual(reader.next(), .line(Data("b".utf8)))
        XCTAssertNil(reader.next())
        XCTAssertFalse(reader.failed)
    }
}
