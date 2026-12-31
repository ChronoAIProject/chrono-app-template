package expo.modules.singlepost

import expo.modules.kotlin.Promise
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import expo.modules.kotlin.sharedobjects.SharedObject
import okhttp3.Call
import okhttp3.Callback
import okhttp3.CookieJar
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.Response
import okio.BufferedSink
import java.io.IOException
import java.util.concurrent.TimeUnit

// Deliver the original status before OkHttp can issue a follow-up GET, even with
// connection retries disabled (503 with Retry-After: 0, or a coalesced HTTP/2 421).
internal class ServerResponse(val status: Int, val retryAfter: String?) : IOException()

private val client = OkHttpClient.Builder()
  .cookieJar(CookieJar.NO_COOKIES)
  .followRedirects(false)
  .followSslRedirects(false)
  .retryOnConnectionFailure(false)
  .addNetworkInterceptor { chain ->
    val response = chain.proceed(chain.request())
    val after = response.header("Retry-After")
    if (chain.request().method == "GET" &&
      (response.code == 421 || (response.code == 503 && after != null))) {
      chain.call().cancel()
      response.close()
      throw ServerResponse(response.code, after)
    }
    response
  }
  .build()

// A 503 with Retry-After: 0 can replay a regular body even with connection retries off.
private fun oneShotBody(json: String) = object : RequestBody() {
  private val bytes = json.toByteArray(Charsets.UTF_8)
  override fun isOneShot() = true
  override fun contentType() = "application/json".toMediaType()
  override fun contentLength() = bytes.size.toLong()
  override fun writeTo(sink: BufferedSink) {
    sink.write(bytes)
  }
}

internal fun singleRequest(url: String, json: String?, remainingMs: Int): Call {
  val deadline = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(remainingMs.toLong())
  val request = Request.Builder().url(url)
  if (json != null) request.post(oneShotBody(json))
  return client.newCall(request.build()).apply { timeout().deadlineNanoTime(deadline) }
}

class PendingRequest(private val call: Call) : SharedObject() {
  fun cancel() = call.cancel()
  override fun sharedObjectDidRelease() = cancel()

  fun send(promise: Promise) {
    if (call.isCanceled() || System.nanoTime() >= call.timeout().deadlineNanoTime()) {
      promise.reject("ERR_REQUEST_STOPPED", "Request stopped", null)
      return
    }
    call.enqueue(object : Callback {
      override fun onFailure(call: Call, e: IOException) {
        if (e is ServerResponse) {
          promise.resolve(mapOf("status" to e.status, "body" to null, "retryAfter" to e.retryAfter))
        } else {
          promise.reject("ERR_REQUEST_FAILED", "Request failed", null)
        }
      }

      override fun onResponse(call: Call, response: Response) {
        try {
          response.use {
            if (!it.isSuccessful) call.cancel()
            val body = if (it.isSuccessful) it.body?.string() else null
            promise.resolve(mapOf("status" to it.code, "body" to body, "retryAfter" to it.header("Retry-After")))
          }
        } catch (e: IOException) {
          onFailure(call, e)
        }
      }
    })
  }
}

class SinglePostModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("SinglePost")
    Class(PendingRequest::class) {
      Constructor { url: String, body: String?, remainingMs: Int ->
        PendingRequest(singleRequest(url, body, remainingMs))
      }
      Function("cancel") { request: PendingRequest -> request.cancel() }
      AsyncFunction("send") { request: PendingRequest, promise: Promise -> request.send(promise) }
    }
  }
}
