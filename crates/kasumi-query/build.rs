fn main() {
    #[cfg(any(
        feature = "learned-scan",
        feature = "makoto-tuples",
        feature = "makoto-decimal",
        feature = "makoto-exact",
        feature = "makoto-rank",
        feature = "makoto-counts",
        feature = "makoto-topk",
        feature = "makoto-predicate",
        feature = "makoto-joint"
    ))]
    #[allow(clippy::single_element_loop)]
    for (name, path) in [
        #[cfg(feature = "learned-scan")]
        ("model", "makoto/model.c"),
        #[cfg(feature = "learned-scan")]
        ("field", "makoto/field/field.c"),
        #[cfg(feature = "makoto-tuples")]
        ("tuple", "makoto/tuples/tuple.c"),
        #[cfg(feature = "makoto-decimal")]
        ("decimal", "makoto/decimal/decimal.c"),
        #[cfg(feature = "makoto-exact")]
        ("exact", "makoto/exact/exact.c"),
        #[cfg(any(feature = "makoto-rank", feature = "makoto-counts"))]
        ("rank", "makoto/rank/rank.c"),
        #[cfg(feature = "makoto-counts")]
        ("cost", "makoto/cost/cost.c"),
        #[cfg(feature = "makoto-counts")]
        ("packed", "makoto/packed/packed.c"),
        #[cfg(feature = "makoto-counts")]
        ("words", "makoto/words/words.c"),
        #[cfg(feature = "makoto-counts")]
        ("cursor", "makoto/cursor/cursor.c"),
        #[cfg(feature = "makoto-counts")]
        ("cutoff", "makoto/cutoff/cutoff.c"),
        #[cfg(feature = "makoto-counts")]
        ("bounds", "makoto/bounds/bounds.c"),
        #[cfg(feature = "makoto-counts")]
        ("winner", "makoto/winner/winner.c"),
        #[cfg(feature = "makoto-counts")]
        ("lowest", "makoto/lowest/lowest.c"),
        #[cfg(feature = "makoto-counts")]
        ("admission", "makoto/admission/admission.c"),
        #[cfg(feature = "makoto-counts")]
        ("remaining", "makoto/remaining/remaining.c"),
        #[cfg(feature = "makoto-counts")]
        ("direction", "makoto/direction/direction.c"),
        #[cfg(feature = "makoto-counts")]
        ("request", "makoto/request/request.c"),
        #[cfg(feature = "makoto-counts")]
        ("intake", "makoto/intake/intake.c"),
        #[cfg(feature = "makoto-counts")]
        ("tally", "makoto/tally/tally.c"),
        #[cfg(feature = "makoto-counts")]
        ("histogram", "makoto/histogram/histogram.c"),
        #[cfg(feature = "makoto-counts")]
        ("residual", "makoto/residual/residual.c"),
        #[cfg(feature = "makoto-counts")]
        ("offset", "makoto/offset/offset.c"),
        #[cfg(feature = "makoto-counts")]
        ("eligibility", "makoto/eligibility/eligibility.c"),
        #[cfg(feature = "makoto-counts")]
        ("tiny", "makoto/tiny/tiny.c"),
        #[cfg(feature = "makoto-counts")]
        ("schedule", "makoto/schedule/schedule.c"),
        #[cfg(feature = "makoto-counts")]
        ("sample", "makoto/sample/sample.c"),
        #[cfg(feature = "makoto-counts")]
        ("ordinal", "makoto/ordinal/ordinal.c"),
        #[cfg(feature = "makoto-counts")]
        ("sparse", "makoto/sparse/sparse.c"),
        #[cfg(feature = "makoto-counts")]
        ("posting", "makoto/posting/posting.c"),
        #[cfg(feature = "makoto-counts")]
        ("primary", "makoto/primary/primary.c"),
        #[cfg(feature = "makoto-topk")]
        ("topk", "makoto/topk/topk.c"),
        #[cfg(feature = "makoto-predicate")]
        ("predicate", "makoto/predicate/predicate.c"),
        #[cfg(feature = "makoto-joint")]
        ("joint", "makoto/joint/joint.c"),
    ] {
        println!("cargo:rerun-if-changed={path}");
        cc::Build::new()
            .file(path)
            .std("c11")
            .compile(&format!("kasumi_{name}"));
    }
}
