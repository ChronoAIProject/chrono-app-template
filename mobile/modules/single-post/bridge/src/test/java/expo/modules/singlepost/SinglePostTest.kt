package expo.modules.singlepost

import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.IOException
import java.net.InetAddress

class SinglePostTest {
  @Test
  fun doesNotFollowRedirectsOrRetryWrites() {
    for (status in listOf(307, 308, 408, 503)) {
      MockWebServer().use { server ->
        server.start(InetAddress.getByName("127.0.0.1"), 0)
        val error = MockResponse().setResponseCode(status)
        if (status == 307 || status == 308) error.setHeader("Location", server.url("/target"))
        if (status == 503) error.setHeader("Retry-After", "0")
        server.enqueue(error)
        server.enqueue(MockResponse().setBody("42"))
        val body = """{"count":1}"""
        singleRequest(server.url("/write").toString(), body, 5000).execute().use {
          assertEquals(status, it.code)
        }
        assertEquals(1, server.requestCount)
        val request = server.takeRequest()
        assertEquals("POST", request.method)
        assertEquals("/write", request.path)
        assertEquals(body, request.body.readUtf8())
      }
    }
  }

  @Test
  fun oneGetAttemptNeverConsumesTheNextResponse() {
    for ((status, after) in listOf(408 to null, 421 to null, 503 to null, 503 to "0", 503 to "30")) {
      MockWebServer().use { server ->
        server.start(InetAddress.getByName("127.0.0.1"), 0)
        val first = MockResponse().setResponseCode(status)
        if (after != null) first.setHeader("Retry-After", after)
        server.enqueue(first)
        server.enqueue(MockResponse().setBody("42"))
        val url = server.url("/read").toString()
        val result = try {
          singleRequest(url, null, 5000).execute().use { it.code to it.header("Retry-After") }
        } catch (reply: ServerResponse) {
          reply.status to reply.retryAfter
        }
        assertEquals(status to after, result)
        assertEquals(1, server.requestCount)
        assertEquals("GET", server.takeRequest().method)
        singleRequest(url, null, 5000).execute().use { assertEquals("42", it.body?.string()) }
        assertEquals(2, server.requestCount)
      }
    }
  }

  @Test
  fun cancellationBeforeSendKeepsTheRequestLocal() {
    MockWebServer().use { server ->
      server.start(InetAddress.getByName("127.0.0.1"), 0)
      server.enqueue(MockResponse().setBody("42"))
      val call = singleRequest(server.url("/write").toString(), "1", 5000)
      call.cancel()
      assertThrows(IOException::class.java) { call.execute().close() }
      assertEquals(0, server.requestCount)
    }
  }
}
