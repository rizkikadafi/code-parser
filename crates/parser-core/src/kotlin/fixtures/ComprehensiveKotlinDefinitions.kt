package com.project.access;

object Time {
   val utcClock = Clock.systemUTC()
}

@Target(AnnotationTarget.CLASS)
annotation class Disposable

data class Project(
   private val absolutePath: String,
   private val name: String
) {
   companion object {
       fun default(): Project = Project("~/", "default-project")
   }
}

fun Project.display(): String {
   return "[$absolutePath] $name"
}

const val BASE_URL = "localhost:8000"
val httpClient = HttpClient()

enum class AccessResult(val message: String) {
   UNKNOWN_PROJECT("Unknown project"),
   ACCESS_EXPIRED("Access expired"),
   ACCESS_OK("Access ok")
}

@Disposable
class ProjectAccessService(
   private val project: Project
) {
   companion object {
       private val logger: Logger = logger<ProjectAccessService>()
   }

   constructor() : this(Project.default())

   private val clock = Time.clock

   fun validateAccess(target: String): AccessResult {
       val requestUrl = "$BASE_URL/access/${project.name}?target=$target&time=${clock.utc()}"
       
       return httpClient
           .get(requestUrl)
           .unsafeInto<AccessResult>()
   }

   fun revokeAccess(target: String) {
       val requestUrl = "$BASE_URL/access/${project.name}/revoke"

       val body = json {
           "target" to target
           "time" to clock.utc()
       }
       
       httpClient
           .post(requestUrl, body, log)
   }
}

fun main() {
   val project = Project("~/project", "sample")
   val service = ProjectAccessService(project)

   println(service.validateAccess(Project.default().display()))
}