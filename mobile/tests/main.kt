// Vecteurs communs et durée de vie, vus de Kotlin. Lancé par foreign.sh avec le chemin
// des vecteurs et un dossier temporaire. Données fictives seulement.
import java.io.File
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.concurrent.atomic.AtomicInteger
import kotlin.system.exitProcess
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withContext
import memora.core.*

inline fun <reified E : Throwable> failure(work: () -> Unit): E {
    try {
        work()
    } catch (error: Throwable) {
        return error as? E ?: throw error
    }
    error("aucune erreur")
}

fun same(found: Any?, expected: Any?, what: Any? = "") =
    check(found == expected) { "$what : $found au lieu de $expected" }

fun noon(date: String): Long =
    LocalDate.parse(date).atTime(12, 0).toEpochSecond(ZoneOffset.UTC)

suspend fun memory() = Memora.open(":memory:", MEMORA_CONTRACT)

fun student(name: String) = ProfileDetails(
    name = name,
    program = Program.College(CollegeGrade.TROISIEME),
    establishment = null,
    timeZone = "Europe/Paris",
    preferences = Preferences(CardSize.STANDARD, Theme.DARK),
)

/** Profil neuf, avec un cours daté du jour. */
suspend fun start(memora: Memora, now: Long): Pair<String, CreatedCourse> {
    val profile = memora.createProfile(student("Élève fictif")).id
    val details = SubjectDetails("Matière", "#3366CC", "generic", null, 100u, null)
    val subject = memora.createSubject(profile, details).id
    val form = memora.draftCourse(profile, now)
        .copy(subjectId = subject, chapter = ChapterChoice.Titled("Chapitre"))
    return profile to memora.createCourse(profile, form)
}

fun name(reason: Reason) = when (reason) {
    Reason.LEARNED -> "Learned"
    Reason.FORGOTTEN -> "Forgotten"
    Reason.BELOW_THRESHOLD -> "BelowThreshold"
    Reason.RECOVERING -> "Recovering"
    Reason.PASSED -> "Passed"
    Reason.FINISHED -> "Finished"
}

suspend fun replay(rows: List<List<String>>) = memory().use { memora ->
    val (profile, course) = start(memora, noon(rows[0][1]))
    val chapter = course.chapterId
    val cycle = course.cycle.id
    for (row in rows) {
        val now = noon(row[1])
        val score = row[2].toInt()
        val session = memora.openGroup(profile, chapter, now).sessions[0]
        val review = session.review.id
        same(session.review.score, null, row)
        val step = session.sheet.step
        same(listOf(step.day, step.threshold).map(Int::toString), row.subList(3, 5), row)

        if (row[5] == "RecallScore") {
            val simulated = failure<MemoraException.Invalid> {
                memora.simulate(profile, cycle, null, score, now)
            }
            val confirmed = failure<MemoraException.Invalid> {
                memora.confirmScore(profile, chapter, review, score, now)
            }
            same(simulated.input, InvalidInput.RECALL_SCORE, row)
            same(confirmed.input, InvalidInput.RECALL_SCORE, row)
            continue
        }
        val simulation = memora.simulate(profile, cycle, null, score, now)
        val scored = memora.confirmScore(profile, chapter, review, score, now)
        val version = scored.sessions[0].review.version
        val done = memora.finishReview(profile, review, version, session.key, now)
        same(memora.finishReview(profile, review, version, session.key, now), done, row)
        same(simulation.outcome, done, row)
        val found = listOf(
            done.attempt.date,
            done.attempt.score.toString(),
            name(done.reason),
            done.next?.step?.day?.toString() ?: "-",
            done.next?.due ?: "-",
            done.next?.lost?.day?.toString() ?: "-",
        )
        same(found, row.subList(1, 3) + row.subList(5, 9), row)
        val day = memora.planning(profile, PlanningView.DAY, row[1], now)
        same(day[0].entries.map { it.mark }, listOf(PlanningMark.Done(score)), row)
    }
    memora.shutdown()
}

suspend fun vectors(path: String) {
    val rows = File(path).readLines()
        .filter { it.isNotEmpty() && !it.startsWith("#") }
        .map { it.split("\t") }
    same(rows.size, 39)
    check(rows.all { it.size == 9 })
    val scenarios = rows.groupBy { it[0] }.values
    same(scenarios.size, 6)
    scenarios.forEach { replay(it) }
}

suspend fun contract(folder: String) {
    same(contractVersion(), MEMORA_CONTRACT)
    val base = File(folder, "refused.sqlite")
    val refused = failure<MemoraException.ContractMismatch> { Memora.open(base.path, "ancien") }
    same(refused.library, MEMORA_CONTRACT)
    check(!base.exists()) { "base créée" }
}

/**
 * Fermer pendant des opérations : chacune aboutit ou échoue avec `Closed`, et la base
 * contient exactement celles qui ont abouti.
 */
suspend fun closing(folder: String) = coroutineScope {
    val path = File(folder, "closing.sqlite").path
    val memora = Memora.open(path, MEMORA_CONTRACT)
    val calls = List(200) { index ->
        async(Dispatchers.Default) {
            try {
                memora.createProfile(student("Élève $index"))
                1
            } catch (_: MemoraException.Closed) {
                0
            }
        }
    }
    // La première a abouti ou presque : les autres sont en cours ou en attente.
    calls.first().await()
    memora.shutdown()
    val created = calls.awaitAll().sum()
    memora.shutdown()
    failure<MemoraException.Closed> { memora.profiles() }
    memora.close()
    // L'objet libéré ne désigne plus rien : la liaison le refuse avant d'appeler Rust.
    failure<IllegalStateException> { memora.profiles() }
    Memora.open(path, MEMORA_CONTRACT).use {
        same(it.profiles().size, created)
        check(created > 0)
        it.shutdown()
    }
}

suspend fun simultaneous() = memory().use { memora ->
    val now = noon("2026-10-01")
    val (profile, course) = start(memora, now)
    val session = memora.openGroup(profile, course.chapterId, now).sessions[0]
    val review = session.review.id
    val scored = memora.confirmScore(profile, course.chapterId, review, 80, now)
    val version = scored.sessions[0].review.version
    val outcomes = coroutineScope {
        List(2) {
            async(Dispatchers.Default) {
                memora.finishReview(profile, review, version, session.key, now)
            }
        }.awaitAll()
    }
    same(outcomes[0], outcomes[1])
    same(memora.planning(profile, PlanningView.DAY, "2026-10-01", now)[0].entries.size, 1)
    memora.shutdown()
}

/** Une coroutine annulée rend la main. L'écriture a lieu entière ou pas du tout. */
suspend fun cancelled() = memory().use { memora ->
    val answered = AtomicInteger()
    coroutineScope {
        val jobs = List(50) { index ->
            launch(Dispatchers.Default, CoroutineStart.UNDISPATCHED) {
                memora.createProfile(student("Élève $index"))
                answered.incrementAndGet()
            }
        }
        jobs.forEach { it.cancelAndJoin() }
    }
    val kept = memora.profiles()
    check(kept.size in answered.get()..50) { "$answered réponses, ${kept.size} profils" }
    memora.createProfile(student("Suivant"))
    same(memora.profiles().size, kept.size + 1)
    memora.shutdown()
}

/** `close` pendant une opération : elle se termine, l'objet n'est libéré qu'ensuite. */
suspend fun released() = coroutineScope {
    val memora = memory()
    val call = async(Dispatchers.Default, CoroutineStart.UNDISPATCHED) {
        memora.createProfile(student("Élève"))
    }
    memora.close()
    same(call.await().details.name, "Élève")
}

suspend fun panic() = memory().use { memora ->
    val error = failure<MemoraException.Internal> { memora.provokePanic("ZZFICTIF") }
    check(error.place.startsWith("api.rs:")) { error.place }
    check("ZZFICTIF" !in "$error ${error.message}")
    same(memora.profiles(), emptyList<ProfileSummary>())
    memora.shutdown()
}

/** Un caractère coupé en deux est refusé par la liaison, avant Rust : pas de `MemoraException`. */
suspend fun halfCharacter() = memory().use { memora ->
    failure<CharacterCodingException> { memora.createProfile(student("Élève \uD83D")) }
    same(memora.profiles(), emptyList<ProfileSummary>())
    memora.shutdown()
}

/** Dans une coroutine annulée, `NonCancellable` attend vraiment la fermeture. */
suspend fun cleanup(folder: String) = coroutineScope {
    val base = File(folder, "cleanup.sqlite")
    val memora = Memora.open(base.path, MEMORA_CONTRACT)
    launch(start = CoroutineStart.UNDISPATCHED) {
        try {
            awaitCancellation()
        } finally {
            withContext(NonCancellable) { memora.shutdown() }
        }
    }.cancelAndJoin()
    failure<MemoraException.Closed> { memora.profiles() }
    memora.close()
}

fun main(args: Array<String>) {
    val (path, folder) = args
    val tests = listOf<Pair<String, suspend () -> Unit>>(
        "vecteurs J3 et J100, scores refusés compris" to { vectors(path) },
        "contrat d'une autre version" to { contract(folder) },
        "fermeture pendant des opérations, puis appels" to { closing(folder) },
        "deux validations simultanées" to { simultaneous() },
        "coroutine annulée" to { cancelled() },
        "objet libéré pendant une opération" to { released() },
        "caractère coupé en deux" to { halfCharacter() },
        "fermeture dans une coroutine annulée" to { cleanup(folder) },
        "panique" to { panic() },
    )
    var failures = 0
    for ((title, test) in tests) {
        try {
            runBlocking { test() }
            println("Kotlin : $title ... ok")
        } catch (error: Throwable) {
            failures += 1
            println("Kotlin : $title ... ÉCHEC, $error")
        }
    }
    exitProcess(if (failures == 0) 0 else 1)
}
