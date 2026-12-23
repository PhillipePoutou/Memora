// Vecteurs communs et durée de vie, vus de Swift. Lancé par foreign.sh avec le chemin
// des vecteurs et un dossier temporaire. Données fictives seulement.
import Foundation
import MemoraCore

struct Failure: Error, CustomStringConvertible {
    let description: String
}

func expect(_ condition: Bool, _ what: @autoclosure () -> String, line: Int = #line) throws {
    if !condition { throw Failure(description: "ligne \(line) : \(what())") }
}

func expectError(
    _ expected: MemoraError, line: Int = #line, _ work: () async throws -> Void
) async throws {
    do {
        try await work()
    } catch let error as MemoraError {
        return try expect(error == expected, "\(error) au lieu de \(expected)", line: line)
    }
    throw Failure(description: "ligne \(line) : aucune erreur")
}

func isRefusedScore(_ work: () async throws -> Void) async throws -> Bool {
    do {
        try await work()
        return false
    } catch MemoraError.Invalid(input: .recallScore, _) {
        return true
    }
}

func noon(_ date: String) throws -> Int64 {
    guard let instant = ISO8601DateFormatter().date(from: date + "T12:00:00Z") else {
        throw Failure(description: "date \(date)")
    }
    return Int64(instant.timeIntervalSince1970)
}

func student(_ name: String) -> ProfileDetails {
    ProfileDetails(
        name: name, program: .college(.troisieme), establishment: nil,
        timeZone: "Europe/Paris", preferences: Preferences(cardSize: .standard, theme: .dark))
}

/// Profil neuf, avec un cours daté du jour.
func start(_ memora: Memora, now: Int64) async throws -> (profile: String, course: CreatedCourse) {
    let profile = try await memora.createProfile(details: student("Élève fictif")).id
    let details = SubjectDetails(
        name: "Matière", color: "#3366CC", icon: "generic", teacher: nil,
        coefficientHundredths: 100, difficulty: nil)
    let subject = try await memora.createSubject(profile: profile, details: details).id
    let draft = try await memora.draftCourse(profile: profile, nowUtc: now)
    let form = NewCourse(
        key: draft.key, subjectId: subject, chapter: .titled(title: "Chapitre"), title: nil,
        description: nil, date: draft.date, deadline: nil, notions: [])
    return (profile, try await memora.createCourse(profile: profile, form: form))
}

func name(_ reason: Reason) -> String {
    switch reason {
    case .learned: "Learned"
    case .forgotten: "Forgotten"
    case .belowThreshold: "BelowThreshold"
    case .recovering: "Recovering"
    case .passed: "Passed"
    case .finished: "Finished"
    }
}

func replay(_ rows: [[String]]) async throws {
    let memora = try await Memora.open(path: ":memory:", contract: memoraContract)
    let (profile, course) = try await start(memora, now: noon(rows[0][1]))
    let (chapter, cycle) = (course.chapterId, course.cycle.id)
    for row in rows {
        let now = try noon(row[1])
        guard let score = Int32(row[2]) else { throw Failure(description: "\(row)") }
        let group = try await memora.openGroup(profile: profile, chapter: chapter, nowUtc: now)
        let session = group.sessions[0]
        let review = session.review.id
        try expect(session.review.score == nil, "\(row) : déjà notée")
        try expect(
            [session.sheet.step.day, session.sheet.step.threshold].map(String.init)
                == [row[3], row[4]], "\(row) : \(session.sheet.step)")

        if row[5] == "RecallScore" {
            let simulated = try await isRefusedScore {
                _ = try await memora.simulate(
                    profile: profile, cycle: cycle, date: nil, score: score, nowUtc: now)
            }
            let confirmed = try await isRefusedScore {
                _ = try await memora.confirmScore(
                    profile: profile, chapter: chapter, review: review, score: score, nowUtc: now)
            }
            try expect(simulated && confirmed, "\(row) : score accepté")
            continue
        }
        let simulation = try await memora.simulate(
            profile: profile, cycle: cycle, date: nil, score: score, nowUtc: now)
        let scored = try await memora.confirmScore(
            profile: profile, chapter: chapter, review: review, score: score, nowUtc: now)
        let version = scored.sessions[0].review.version
        let done = try await memora.finishReview(
            profile: profile, review: review, version: version, key: session.key, nowUtc: now)
        let again = try await memora.finishReview(
            profile: profile, review: review, version: version, key: session.key, nowUtc: now)
        try expect(done == again, "\(row) : seconde validation différente")
        try expect(done == simulation.outcome, "\(row) : simulation différente")
        let found = [
            done.attempt.date, String(done.attempt.score), name(done.reason),
            done.next.map { String($0.step.day) } ?? "-", done.next?.due ?? "-",
            done.next?.lost.map { String($0.day) } ?? "-",
        ]
        try expect(found == [row[1], row[2]] + row[5...8], "\(row) : \(found)")
        let day = try await memora.planning(
            profile: profile, view: .day, date: row[1], nowUtc: now)
        try expect(day[0].entries.map(\.mark) == [.done(score: score)], "\(row) : planning")
    }
    await memora.shutdown()
}

func vectors(_ path: String) async throws {
    let rows = try String(contentsOfFile: path, encoding: .utf8)
        .split(whereSeparator: \.isNewline)
        .filter { !$0.hasPrefix("#") }
        .map { $0.split(separator: "\t").map(String.init) }
    try expect(rows.count == 39 && rows.allSatisfy { $0.count == 9 }, "\(rows.count) lignes")
    var scenarios: [[[String]]] = []
    for row in rows {
        if scenarios.last?.last?[0] == row[0] {
            scenarios[scenarios.count - 1].append(row)
        } else {
            scenarios.append([row])
        }
    }
    try expect(scenarios.count == 6, "\(scenarios.count) scénarios")
    for scenario in scenarios { try await replay(scenario) }
}

func contract(_ folder: String) async throws {
    try expect(contractVersion() == memoraContract, "contrat \(contractVersion())")
    let path = folder + "/refused.sqlite"
    try await expectError(.ContractMismatch(library: memoraContract, bindings: "ancien")) {
        _ = try await Memora.open(path: path, contract: "ancien")
    }
    try expect(!FileManager.default.fileExists(atPath: path), "base créée")
}

/// Fermer pendant des opérations : chacune aboutit ou échoue avec `Closed`, et la base
/// contient exactement celles qui ont abouti.
func closing(_ folder: String) async throws {
    let path = folder + "/closing.sqlite"
    let memora = try await Memora.open(path: path, contract: memoraContract)
    let created = try await withThrowingTaskGroup(of: Bool.self) { group in
        for index in 0..<200 {
            group.addTask {
                do {
                    _ = try await memora.createProfile(details: student("Élève \(index)"))
                    return true
                } catch MemoraError.Closed {
                    return false
                }
            }
        }
        // La première a abouti : les autres sont en cours ou en attente.
        var created = try await group.next() == true ? 1 : 0
        await memora.shutdown()
        for try await done in group where done { created += 1 }
        return created
    }
    await memora.shutdown()
    try await expectError(.Closed) { _ = try await memora.profiles() }
    let reopened = try await Memora.open(path: path, contract: memoraContract)
    let kept = try await reopened.profiles().count
    try expect(kept == created && created > 0, "\(kept) profils pour \(created) réponses")
    await reopened.shutdown()
}

func simultaneous() async throws {
    let memora = try await Memora.open(path: ":memory:", contract: memoraContract)
    let now = try noon("2026-10-01")
    let (profile, course) = try await start(memora, now: now)
    let group = try await memora.openGroup(
        profile: profile, chapter: course.chapterId, nowUtc: now)
    let session = group.sessions[0]
    let scored = try await memora.confirmScore(
        profile: profile, chapter: course.chapterId, review: session.review.id, score: 80,
        nowUtc: now)
    let version = scored.sessions[0].review.version
    async let first = memora.finishReview(
        profile: profile, review: session.review.id, version: version, key: session.key,
        nowUtc: now)
    async let second = memora.finishReview(
        profile: profile, review: session.review.id, version: version, key: session.key,
        nowUtc: now)
    let outcomes = try await (first, second)
    try expect(outcomes.0 == outcomes.1, "deux suites différentes")
    let day = try await memora.planning(
        profile: profile, view: .day, date: "2026-10-01", nowUtc: now)
    try expect(day[0].entries.count == 1, "deux séances")
    await memora.shutdown()
}

/// Une tâche annulée attend la réponse : l'écriture a lieu, rien n'est perdu.
func cancelled() async throws {
    let memora = try await Memora.open(path: ":memory:", contract: memoraContract)
    let task = Task { try await memora.createProfile(details: student("Élève")) }
    task.cancel()
    let created = try await task.value
    let kept = try await memora.profiles().map(\.id)
    try expect(kept == [created.id], "\(kept)")
    await memora.shutdown()
}

/// L'opération retient l'objet : le libérer pendant qu'elle court est sans effet sur elle.
func released() async throws {
    var memora: Memora? = try await Memora.open(path: ":memory:", contract: memoraContract)
    let task = Task { [memora] in try await memora!.createProfile(details: student("Élève")) }
    memora = nil
    let created = try await task.value
    try expect(created.details.name == "Élève", "\(created)")
}

func panic() async throws {
    let memora = try await Memora.open(path: ":memory:", contract: memoraContract)
    do {
        try await memora.provokePanic(text: "ZZFICTIF")
        throw Failure(description: "aucune erreur")
    } catch let error as MemoraError {
        guard case .Internal(let place) = error else { throw error }
        try expect(place.hasPrefix("api.rs:"), place)
        try expect(!"\(error) \(error.localizedDescription)".contains("ZZFICTIF"), "\(error)")
    }
    let kept = try await memora.profiles()
    try expect(kept.isEmpty, "base inutilisable")
    await memora.shutdown()
}

let (vectorsPath, folder) = (CommandLine.arguments[1], CommandLine.arguments[2])
let tests: [(String, () async throws -> Void)] = [
    ("vecteurs J3 et J100, scores refusés compris", { try await vectors(vectorsPath) }),
    ("contrat d'une autre version", { try await contract(folder) }),
    ("fermeture pendant des opérations, puis appels", { try await closing(folder) }),
    ("deux validations simultanées", simultaneous),
    ("tâche annulée", cancelled),
    ("objet libéré pendant une opération", released),
    ("panique", panic),
]
var failures = 0
for (title, test) in tests {
    do {
        try await test()
        print("Swift : \(title) ... ok")
    } catch {
        failures += 1
        print("Swift : \(title) ... ÉCHEC, \(error)")
    }
}
exit(failures == 0 ? 0 : 1)
