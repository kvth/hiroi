package io.github.kvth.hiroi

/** Characters [start] to [end] (exclusive) of a text, written with [reading] over them: a web page's <ruby> */
data class Ruby(val start: Int, val end: Int, val reading: String)
