package io.github.kvth.hiroi.dictionary

/** Dictionary updates as Yomitan does them (the Rust core checks them; [DictionaryDownload] downloads one) */
object DictionaryUpdates {
    /** A newer [revision] of a dictionary, at [downloadUrl] */
    data class Update(val revision: String, val downloadUrl: String)
}
