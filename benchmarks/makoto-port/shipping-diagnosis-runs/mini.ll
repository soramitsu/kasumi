; ModuleID = 'main.d12cdd95c3dfd23b-cgu.0'
source_filename = "main.d12cdd95c3dfd23b-cgu.0"
target datalayout = "e-m:o-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-n32:64-S128-Fn32"
target triple = "arm64-apple-macosx11.0.0"

%"std::ffi::os_str::OsString" = type { %"std::sys::os_str::bytes::Buf" }
%"std::sys::os_str::bytes::Buf" = type { %"alloc::vec::Vec<u8>" }
%"alloc::vec::Vec<u8>" = type { %"alloc::raw_vec::RawVec<u8>", i64 }
%"alloc::raw_vec::RawVec<u8>" = type { %"alloc::raw_vec::RawVecInner", %"core::marker::PhantomData<u8>" }
%"alloc::raw_vec::RawVecInner" = type { i64, ptr, %"alloc::alloc::Global" }
%"alloc::alloc::Global" = type {}
%"core::marker::PhantomData<u8>" = type {}

@vtable.0 = private unnamed_addr constant <{ [24 x i8], ptr, ptr, ptr }> <{ [24 x i8] c"\00\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00\08\00\00\00\00\00\00\00", ptr @_RNSNvYNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0INtNtNtCsgtPOCBgevO_4core3ops8function6FnOnceuE9call_once6vtableCshXqY3UYjyfD_4main, ptr @_RNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0CshXqY3UYjyfD_4main, ptr @_RNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0CshXqY3UYjyfD_4main }>, align 8
@alloc_61247b90e1706a3f65e71312b599d3d1 = private unnamed_addr constant [4 x i8] c"\C0\01\0A\00", align 1

; std::rt::lang_start::<()>
; Function Attrs: uwtable
define hidden noundef i64 @_RINvNtCsa9BKTri5B3M_3std2rt10lang_startuECshXqY3UYjyfD_4main(ptr noundef nonnull %main, i64 noundef %argc, ptr noundef %argv, i8 noundef %sigpipe) unnamed_addr #0 {
start:
  %_7 = alloca [8 x i8], align 8
  call void @llvm.lifetime.start.p0(ptr nonnull %_7)
  store ptr %main, ptr %_7, align 8
; call std::rt::lang_start_internal
  %_0 = call noundef i64 @_RNvNtCsa9BKTri5B3M_3std2rt19lang_start_internal(ptr noundef nonnull %_7, ptr noalias noundef readonly align 8 captures(address, read_provenance) dereferenceable(48) @vtable.0, i64 noundef %argc, ptr noundef %argv, i8 noundef %sigpipe)
  call void @llvm.lifetime.end.p0(ptr nonnull %_7)
  ret i64 %_0
}

; core::ptr::drop_glue::<std::env::Args>
; Function Attrs: nounwind uwtable
define internal fastcc void @_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env4ArgsECshXqY3UYjyfD_4main(ptr noalias noundef nonnull readonly align 8 captures(none) dereferenceable(32) %_1) unnamed_addr #1 personality ptr @rust_eh_personality {
start:
  tail call void @llvm.experimental.noalias.scope.decl(metadata !3)
  tail call void @llvm.experimental.noalias.scope.decl(metadata !6)
  tail call void @llvm.experimental.noalias.scope.decl(metadata !9)
  tail call void @llvm.experimental.noalias.scope.decl(metadata !12)
  %0 = getelementptr inbounds nuw i8, ptr %_1, i64 8
  %self.val.i.i.i.i = load ptr, ptr %0, align 8, !alias.scope !15, !nonnull !16, !noundef !16
  %1 = getelementptr inbounds nuw i8, ptr %_1, i64 24
  %self.val1.i.i.i.i = load ptr, ptr %1, align 8, !alias.scope !15, !nonnull !16, !noundef !16
  %2 = ptrtoint ptr %self.val1.i.i.i.i to i64
  %3 = ptrtoint ptr %self.val.i.i.i.i to i64
  %4 = sub nuw i64 %2, %3
  %5 = udiv exact i64 %4, 24
  tail call void @llvm.experimental.noalias.scope.decl(metadata !17)
  %_710.i.i.i.i.i = icmp eq ptr %self.val1.i.i.i.i, %self.val.i.i.i.i
  br i1 %_710.i.i.i.i.i, label %bb5.i.i.i.i, label %bb5.i.i.i.i.i

bb5.i.i.i.i.i:                                    ; preds = %start, %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i
  %_3.sroa.0.011.i.i.i.i.i = phi i64 [ %6, %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i ], [ 0, %start ]
  %_6.i.i.i.i.i = getelementptr inbounds nuw %"std::ffi::os_str::OsString", ptr %self.val.i.i.i.i, i64 %_3.sroa.0.011.i.i.i.i.i
  %6 = add nuw nsw i64 %_3.sroa.0.011.i.i.i.i.i, 1
  %_6.val.i.i.i.i.i = load i64, ptr %_6.i.i.i.i.i, align 8, !alias.scope !17, !noalias !15
  %7 = icmp eq i64 %_6.val.i.i.i.i.i, 0
  br i1 %7, label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i, label %bb2.i.i.i4.i.i.i.i.i.i.i.i

bb2.i.i.i4.i.i.i.i.i.i.i.i:                       ; preds = %bb5.i.i.i.i.i
  %8 = getelementptr i8, ptr %_6.i.i.i.i.i, i64 8
  %_6.val7.i.i.i.i.i = load ptr, ptr %8, align 8, !alias.scope !17, !noalias !15, !nonnull !16, !noundef !16
; call __rustc::__rust_dealloc
  tail call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %_6.val7.i.i.i.i.i, i64 noundef %_6.val.i.i.i.i.i, i64 noundef range(i64 1, -9223372036854775807) 1) #12, !noalias !20
  br label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i

_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i: ; preds = %bb2.i.i.i4.i.i.i.i.i.i.i.i, %bb5.i.i.i.i.i
  %_7.i.i.i.i.i = icmp eq i64 %6, %5
  br i1 %_7.i.i.i.i.i, label %bb5.i.i.i.i, label %bb5.i.i.i.i.i

bb5.i.i.i.i:                                      ; preds = %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i, %start
  %9 = getelementptr inbounds nuw i8, ptr %_1, i64 16
  %capacity2.i.i3.i.i.i.i = load i64, ptr %9, align 8, !alias.scope !15, !noundef !16
  %10 = icmp eq i64 %capacity2.i.i3.i.i.i.i, 0
  br i1 %10, label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main.exit, label %bb2.i.i.i.i.i4.i.i.i.i

bb2.i.i.i.i.i4.i.i.i.i:                           ; preds = %bb5.i.i.i.i
  %ptr.i.i5.i.i.i.i = load ptr, ptr %_1, align 8, !alias.scope !15, !nonnull !16, !noundef !16
  %alloc_size.i.i.i.i.i.i6.i.i.i.i = mul nuw i64 %capacity2.i.i3.i.i.i.i, 24
; call __rustc::__rust_dealloc
  tail call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %ptr.i.i5.i.i.i.i, i64 noundef %alloc_size.i.i.i.i.i.i6.i.i.i.i, i64 noundef range(i64 1, -9223372036854775807) 8) #12, !noalias !15
  br label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main.exit

_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main.exit: ; preds = %bb5.i.i.i.i, %bb2.i.i.i.i.i4.i.i.i.i
  ret void
}

; std::sys::backtrace::__rust_begin_short_backtrace::<fn(), ()>
; Function Attrs: noinline uwtable
define internal fastcc void @_RINvNtNtCsa9BKTri5B3M_3std3sys9backtrace28___rust_begin_short_backtraceFEuuECshXqY3UYjyfD_4main(ptr noundef nonnull readonly captures(none) %f) unnamed_addr #2 {
start:
  tail call void %f()
  tail call void asm sideeffect "", "~{memory}"() #12, !srcloc !21
  ret void
}

; std::rt::lang_start::<()>::{closure#0}
; Function Attrs: inlinehint uwtable
define internal noundef i32 @_RNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0CshXqY3UYjyfD_4main(ptr noalias noundef readonly align 8 captures(none) dereferenceable(8) %_1) unnamed_addr #3 {
start:
  %_4 = load ptr, ptr %_1, align 8, !nonnull !16, !noundef !16
; call std::sys::backtrace::__rust_begin_short_backtrace::<fn(), ()>
  tail call fastcc void @_RINvNtNtCsa9BKTri5B3M_3std3sys9backtrace28___rust_begin_short_backtraceFEuuECshXqY3UYjyfD_4main(ptr noundef nonnull %_4)
  ret i32 0
}

; <std::rt::lang_start<()>::{closure#0} as core::ops::function::FnOnce<()>>::call_once::{shim:vtable#0}
; Function Attrs: inlinehint uwtable
define internal noundef i32 @_RNSNvYNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0INtNtNtCsgtPOCBgevO_4core3ops8function6FnOnceuE9call_once6vtableCshXqY3UYjyfD_4main(ptr noundef readonly captures(none) %_1) unnamed_addr #3 personality ptr @rust_eh_personality {
start:
  %0 = load ptr, ptr %_1, align 8, !nonnull !16, !noundef !16
; call std::sys::backtrace::__rust_begin_short_backtrace::<fn(), ()>
  tail call fastcc void @_RINvNtNtCsa9BKTri5B3M_3std3sys9backtrace28___rust_begin_short_backtraceFEuuECshXqY3UYjyfD_4main(ptr noundef nonnull readonly %0), !noalias !22
  ret i32 0
}

; main::hot
; Function Attrs: noinline nounwind uwtable
define internal fastcc noundef i64 @_RNvCshXqY3UYjyfD_4main3hot(ptr noalias noundef nonnull readonly align 8 captures(none) %x.0, i64 noundef range(i64 0, 1152921504606846976) %x.1) unnamed_addr #4 personality ptr @rust_eh_personality {
start:
  %0 = icmp eq i64 %x.1, 0
  br i1 %0, label %_RINvXs2J_NtNtCsgtPOCBgevO_4core5slice4iterINtB7_4IteryENtNtNtNtBb_4iter6traits8iterator8Iterator4foldyNCINvNtNtBX_8adapters3map8map_foldRyyyNCNvCshXqY3UYjyfD_4main3hot0NCB2g_s_0E0EB2i_.exit, label %bb8.i

bb8.i:                                            ; preds = %start, %bb8.i
  %i.sroa.0.0.i = phi i64 [ %_27.i, %bb8.i ], [ 0, %start ]
  %acc.sroa.0.0.i = phi i64 [ %_0.i1.i.i, %bb8.i ], [ 0, %start ]
  %_45.i = getelementptr inbounds nuw i64, ptr %x.0, i64 %i.sroa.0.0.i
  %_45.val.i = load i64, ptr %_45.i, align 8, !noundef !16
  %_0.i.i.i = tail call noundef i64 @tiny(i64 noundef %_45.val.i, i64 noundef 1000) #12
  %_0.i1.i.i = xor i64 %_0.i.i.i, %acc.sroa.0.0.i
  %_27.i = add nuw nsw i64 %i.sroa.0.0.i, 1
  %_28.i = icmp eq i64 %_27.i, %x.1
  br i1 %_28.i, label %_RINvXs2J_NtNtCsgtPOCBgevO_4core5slice4iterINtB7_4IteryENtNtNtNtBb_4iter6traits8iterator8Iterator4foldyNCINvNtNtBX_8adapters3map8map_foldRyyyNCNvCshXqY3UYjyfD_4main3hot0NCB2g_s_0E0EB2i_.exit, label %bb8.i

_RINvXs2J_NtNtCsgtPOCBgevO_4core5slice4iterINtB7_4IteryENtNtNtNtBb_4iter6traits8iterator8Iterator4foldyNCINvNtNtBX_8adapters3map8map_foldRyyyNCNvCshXqY3UYjyfD_4main3hot0NCB2g_s_0E0EB2i_.exit: ; preds = %bb8.i, %start
  %_0.sroa.0.0.i = phi i64 [ 0, %start ], [ %_0.i1.i.i, %bb8.i ]
  ret i64 %_0.sroa.0.0.i
}

; main::main
; Function Attrs: uwtable
define hidden void @_RNvCshXqY3UYjyfD_4main4main() unnamed_addr #0 personality ptr @rust_eh_personality {
start:
  %_5.i = alloca [24 x i8], align 8
  %args = alloca [16 x i8], align 8
  %_10 = alloca [8 x i8], align 8
  %_6 = alloca [32 x i8], align 8
  call void @llvm.lifetime.start.p0(ptr nonnull %_6)
; call std::env::args
  call void @_RNvNtCsa9BKTri5B3M_3std3env4args(ptr noalias noundef nonnull sret([32 x i8]) align 8 captures(none) dereferenceable(32) %_6)
  tail call void @llvm.experimental.noalias.scope.decl(metadata !25)
  %x.sroa.4.0._5.sroa_idx.i = getelementptr inbounds nuw i8, ptr %_5.i, i64 8
  br label %bb1.i

bb1.i:                                            ; preds = %bb4.i, %start
  %accum.sroa.0.0.i = phi i64 [ 0, %start ], [ %_4.0.i.i, %bb4.i ]
  call void @llvm.lifetime.start.p0(ptr nonnull %_5.i), !noalias !25
; invoke <std::env::Args as core::iter::traits::iterator::Iterator>::next
  invoke void @_RNvXsa_NtCsa9BKTri5B3M_3std3envNtB5_4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4next(ptr noalias noundef nonnull sret([24 x i8]) align 8 captures(none) dereferenceable(24) %_5.i, ptr noalias noundef nonnull align 8 dereferenceable(32) %_6)
          to label %bb2.i unwind label %cleanup.i

common.resume:                                    ; preds = %cleanup, %bb2.i.i.i4.i, %cleanup.i
  %common.resume.op = phi { ptr, i32 } [ %0, %cleanup.i ], [ %21, %bb2.i.i.i4.i ], [ %21, %cleanup ]
  resume { ptr, i32 } %common.resume.op

cleanup.i:                                        ; preds = %bb1.i
  %0 = landingpad { ptr, i32 }
          cleanup
; call core::ptr::drop_glue::<std::env::Args>
  call fastcc void @_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env4ArgsECshXqY3UYjyfD_4main(ptr noalias noundef nonnull align 8 dereferenceable(32) %_6) #13
  br label %common.resume

bb2.i:                                            ; preds = %bb1.i
  %1 = load i64, ptr %_5.i, align 8, !range !28, !noalias !25, !noundef !16
  switch i64 %1, label %bb2.i.i.i4.i.i.i.i [
    i64 -1, label %bb5.i
    i64 0, label %bb4.i
  ]

bb2.i.i.i4.i.i.i.i:                               ; preds = %bb2.i
  %x.sroa.4.0.copyload.i = load ptr, ptr %x.sroa.4.0._5.sroa_idx.i, align 8, !noalias !25, !nonnull !16, !noundef !16
; call __rustc::__rust_dealloc
  call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %x.sroa.4.0.copyload.i, i64 noundef %1, i64 noundef range(i64 1, -9223372036854775807) 1) #12
  br label %bb4.i

bb5.i:                                            ; preds = %bb2.i
  call void @llvm.lifetime.end.p0(ptr nonnull %_5.i), !noalias !25
  call void @llvm.experimental.noalias.scope.decl(metadata !29)
  call void @llvm.experimental.noalias.scope.decl(metadata !32)
  call void @llvm.experimental.noalias.scope.decl(metadata !35)
  call void @llvm.experimental.noalias.scope.decl(metadata !38)
  call void @llvm.experimental.noalias.scope.decl(metadata !41)
  %2 = getelementptr inbounds nuw i8, ptr %_6, i64 8
  %self.val.i.i.i.i.i.i = load ptr, ptr %2, align 8, !alias.scope !44, !nonnull !16, !noundef !16
  %3 = getelementptr inbounds nuw i8, ptr %_6, i64 24
  %self.val1.i.i.i.i.i.i = load ptr, ptr %3, align 8, !alias.scope !44, !nonnull !16, !noundef !16
  %4 = ptrtoint ptr %self.val1.i.i.i.i.i.i to i64
  %5 = ptrtoint ptr %self.val.i.i.i.i.i.i to i64
  %6 = sub nuw i64 %4, %5
  %7 = udiv exact i64 %6, 24
  call void @llvm.experimental.noalias.scope.decl(metadata !45)
  %_710.i.i.i.i.i.i.i = icmp eq ptr %self.val1.i.i.i.i.i.i, %self.val.i.i.i.i.i.i
  br i1 %_710.i.i.i.i.i.i.i, label %bb5.i.i.i.i.i.i, label %bb5.i.i.i.i.i.i.i

bb5.i.i.i.i.i.i.i:                                ; preds = %bb5.i, %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i.i.i
  %_3.sroa.0.011.i.i.i.i.i.i.i = phi i64 [ %8, %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i.i.i ], [ 0, %bb5.i ]
  %_6.i.i.i.i.i.i.i = getelementptr inbounds nuw %"std::ffi::os_str::OsString", ptr %self.val.i.i.i.i.i.i, i64 %_3.sroa.0.011.i.i.i.i.i.i.i
  %8 = add nuw nsw i64 %_3.sroa.0.011.i.i.i.i.i.i.i, 1
  %_6.val.i.i.i.i.i.i.i = load i64, ptr %_6.i.i.i.i.i.i.i, align 8, !alias.scope !45, !noalias !48
  %9 = icmp eq i64 %_6.val.i.i.i.i.i.i.i, 0
  br i1 %9, label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i.i.i, label %bb2.i.i.i4.i.i.i.i.i.i.i.i.i.i

bb2.i.i.i4.i.i.i.i.i.i.i.i.i.i:                   ; preds = %bb5.i.i.i.i.i.i.i
  %10 = getelementptr i8, ptr %_6.i.i.i.i.i.i.i, i64 8
  %_6.val7.i.i.i.i.i.i.i = load ptr, ptr %10, align 8, !alias.scope !45, !noalias !48, !nonnull !16, !noundef !16
; call __rustc::__rust_dealloc
  call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %_6.val7.i.i.i.i.i.i.i, i64 noundef %_6.val.i.i.i.i.i.i.i, i64 noundef range(i64 1, -9223372036854775807) 1) #12, !noalias !49
  br label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i.i.i

_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i.i.i: ; preds = %bb2.i.i.i4.i.i.i.i.i.i.i.i.i.i, %bb5.i.i.i.i.i.i.i
  %_7.i.i.i.i.i.i.i = icmp eq i64 %8, %7
  br i1 %_7.i.i.i.i.i.i.i, label %bb5.i.i.i.i.i.i, label %bb5.i.i.i.i.i.i.i

bb5.i.i.i.i.i.i:                                  ; preds = %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main.exit.i.i.i.i.i.i.i, %bb5.i
  %11 = getelementptr inbounds nuw i8, ptr %_6, i64 16
  %capacity2.i.i3.i.i.i.i.i.i = load i64, ptr %11, align 8, !alias.scope !44, !noundef !16
  %12 = icmp eq i64 %capacity2.i.i3.i.i.i.i.i.i, 0
  br i1 %12, label %_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main.exit, label %bb2.i.i.i.i.i4.i.i.i.i.i.i

bb2.i.i.i.i.i4.i.i.i.i.i.i:                       ; preds = %bb5.i.i.i.i.i.i
  %ptr.i.i5.i.i.i.i.i.i = load ptr, ptr %_6, align 8, !alias.scope !44, !nonnull !16, !noundef !16
  %alloc_size.i.i.i.i.i.i6.i.i.i.i.i.i = mul nuw i64 %capacity2.i.i3.i.i.i.i.i.i, 24
; call __rustc::__rust_dealloc
  call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %ptr.i.i5.i.i.i.i.i.i, i64 noundef %alloc_size.i.i.i.i.i.i6.i.i.i.i.i.i, i64 noundef range(i64 1, -9223372036854775807) 8) #12, !noalias !48
  br label %_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main.exit

bb4.i:                                            ; preds = %bb2.i.i.i4.i.i.i.i, %bb2.i
  %_4.0.i.i = add i64 %accum.sroa.0.0.i, 1
  call void @llvm.lifetime.end.p0(ptr nonnull %_5.i), !noalias !25
  br label %bb1.i

_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main.exit: ; preds = %bb5.i.i.i.i.i.i, %bb2.i.i.i.i.i4.i.i.i.i.i.i
  call void @llvm.lifetime.end.p0(ptr nonnull %_6)
  %_3 = mul i64 %accum.sroa.0.0.i, 100
  %_34.0.i.i.i = mul i64 %accum.sroa.0.0.i, 800
  %_34.1.i.i.i = icmp ult i64 %_3, 2305843009213693952
  %_39.i.i.i = icmp ult i64 %_34.0.i.i.i, 9223372036854775801
  %or.cond.i.i.i = and i1 %_34.1.i.i.i, %_39.i.i.i
  br i1 %or.cond.i.i.i, label %bb18.i.i.i, label %bb3.i.i, !prof !50

bb18.i.i.i:                                       ; preds = %_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main.exit
  %13 = icmp eq i64 %_34.0.i.i.i, 0
  br i1 %13, label %_RNvMs_NtCslJsSqIQKwiA_5alloc3vecINtB4_3VecyE7reserveCshXqY3UYjyfD_4main.exit.i.i.i, label %_RNvXs_NtCslJsSqIQKwiA_5alloc5allocNtB4_6GlobalNtNtCsgtPOCBgevO_4core5alloc9Allocator8allocate.exit.i.i.i

_RNvXs_NtCslJsSqIQKwiA_5alloc5allocNtB4_6GlobalNtNtCsgtPOCBgevO_4core5alloc9Allocator8allocate.exit.i.i.i: ; preds = %bb18.i.i.i
; call __rustc::__rust_no_alloc_shim_is_unstable_v2
  call void @_RNvCs9wFQrvczXsK_7___rustc35___rust_no_alloc_shim_is_unstable_v2() #12, !noalias !51
; call __rustc::__rust_alloc
  %14 = call noundef align 8 ptr @_RNvCs9wFQrvczXsK_7___rustc12___rust_alloc(i64 noundef range(i64 0, 9223372036854775801) %_34.0.i.i.i, i64 noundef 8) #12, !noalias !51
  %15 = icmp eq ptr %14, null
  br i1 %15, label %bb3.i.i, label %bb10.i.i.i

bb10.i.i.i:                                       ; preds = %_RNvXs_NtCslJsSqIQKwiA_5alloc5allocNtB4_6GlobalNtNtCsgtPOCBgevO_4core5alloc9Allocator8allocate.exit.i.i.i
  %16 = ptrtoint ptr %14 to i64
  br label %_RNvMs_NtCslJsSqIQKwiA_5alloc3vecINtB4_3VecyE7reserveCshXqY3UYjyfD_4main.exit.i.i.i

bb3.i.i:                                          ; preds = %_RNvXs_NtCslJsSqIQKwiA_5alloc5allocNtB4_6GlobalNtNtCsgtPOCBgevO_4core5alloc9Allocator8allocate.exit.i.i.i, %_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main.exit
  %_4.sroa.4.0.ph.i.i = phi i64 [ 8, %_RNvXs_NtCslJsSqIQKwiA_5alloc5allocNtB4_6GlobalNtNtCsgtPOCBgevO_4core5alloc9Allocator8allocate.exit.i.i.i ], [ 0, %_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main.exit ]
; call alloc::raw_vec::handle_error
  call void @_RNvNtCslJsSqIQKwiA_5alloc7raw_vec12handle_error(i64 noundef %_4.sroa.4.0.ph.i.i, i64 %_34.0.i.i.i) #14, !noalias !56
  unreachable

_RNvMs_NtCslJsSqIQKwiA_5alloc3vecINtB4_3VecyE7reserveCshXqY3UYjyfD_4main.exit.i.i.i: ; preds = %bb10.i.i.i, %bb18.i.i.i
  %_4.sroa.4.0.i.i = phi i64 [ %_3, %bb10.i.i.i ], [ 0, %bb18.i.i.i ]
  %_4.sroa.10.0.i.i = phi i64 [ %16, %bb10.i.i.i ], [ 8, %bb18.i.i.i ]
  %17 = inttoptr i64 %_4.sroa.10.0.i.i to ptr
  %_7.i.i = icmp samesign ule i64 %_3, %_4.sroa.4.0.i.i
  call void @llvm.assume(i1 %_7.i.i)
  %_0.i.i.i11.not.i.i.i.i.i = icmp eq i64 %_3, 0
  br i1 %_0.i.i.i11.not.i.i.i.i.i, label %_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main.exit, label %bb3.i.i.i.i.i

bb3.i.i.i.i.i:                                    ; preds = %_RNvMs_NtCslJsSqIQKwiA_5alloc3vecINtB4_3VecyE7reserveCshXqY3UYjyfD_4main.exit.i.i.i, %bb3.i.i.i.i.i
  %18 = phi i64 [ %19, %bb3.i.i.i.i.i ], [ 0, %_RNvMs_NtCslJsSqIQKwiA_5alloc3vecINtB4_3VecyE7reserveCshXqY3UYjyfD_4main.exit.i.i.i ]
  %19 = add nuw i64 %18, 1
  %_3.i.i.i.i.i.i.i = getelementptr inbounds nuw i64, ptr %17, i64 %18
  store i64 %18, ptr %_3.i.i.i.i.i.i.i, align 8, !noalias !57
  %exitcond.not.i.i.i.i.i = icmp eq i64 %19, %_3
  br i1 %exitcond.not.i.i.i.i.i, label %_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main.exit, label %bb3.i.i.i.i.i

_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main.exit: ; preds = %bb3.i.i.i.i.i, %_RNvMs_NtCslJsSqIQKwiA_5alloc3vecINtB4_3VecyE7reserveCshXqY3UYjyfD_4main.exit.i.i.i
  call void @llvm.lifetime.start.p0(ptr nonnull %_10)
; call main::hot
  %20 = call fastcc noundef i64 @_RNvCshXqY3UYjyfD_4main3hot(ptr noalias noundef nonnull readonly align 8 captures(address, read_provenance) %17, i64 noundef %_3)
  store i64 %20, ptr %_10, align 8
  call void @llvm.lifetime.start.p0(ptr nonnull %args)
  store ptr %_10, ptr %args, align 8
  %_13.sroa.4.0..sroa_idx = getelementptr inbounds nuw i8, ptr %args, i64 8
  store ptr @_RNvXsd_NtNtNtCsgtPOCBgevO_4core3fmt3num3impyNtB9_7Display3fmt, ptr %_13.sroa.4.0..sroa_idx, align 8
; invoke std::io::stdio::_print
  invoke void @_RNvNtNtCsa9BKTri5B3M_3std2io5stdio6__print(ptr noundef nonnull @alloc_61247b90e1706a3f65e71312b599d3d1, ptr noundef nonnull %args)
          to label %bb2 unwind label %cleanup

cleanup:                                          ; preds = %_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main.exit
  %21 = landingpad { ptr, i32 }
          cleanup
  %22 = icmp eq i64 %_4.sroa.4.0.i.i, 0
  br i1 %22, label %common.resume, label %bb2.i.i.i4.i

bb2.i.i.i4.i:                                     ; preds = %cleanup
  %alloc_size.i.i.i.i5.i = shl nuw i64 %_4.sroa.4.0.i.i, 3
; call __rustc::__rust_dealloc
  call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %17, i64 noundef %alloc_size.i.i.i.i5.i, i64 noundef range(i64 1, -9223372036854775807) 8) #12
  br label %common.resume

bb2:                                              ; preds = %_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main.exit
  call void @llvm.lifetime.end.p0(ptr nonnull %args)
  call void @llvm.lifetime.end.p0(ptr nonnull %_10)
  %23 = icmp eq i64 %_4.sroa.4.0.i.i, 0
  br i1 %23, label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtCslJsSqIQKwiA_5alloc3vec3VecyEECshXqY3UYjyfD_4main.exit9, label %bb2.i.i.i4.i7

bb2.i.i.i4.i7:                                    ; preds = %bb2
  %alloc_size.i.i.i.i5.i8 = shl nuw i64 %_4.sroa.4.0.i.i, 3
; call __rustc::__rust_dealloc
  call void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr noundef nonnull %17, i64 noundef %alloc_size.i.i.i.i5.i8, i64 noundef range(i64 1, -9223372036854775807) 8) #12
  br label %_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtCslJsSqIQKwiA_5alloc3vec3VecyEECshXqY3UYjyfD_4main.exit9

_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtCslJsSqIQKwiA_5alloc3vec3VecyEECshXqY3UYjyfD_4main.exit9: ; preds = %bb2, %bb2.i.i.i4.i7
  ret void
}

; Function Attrs: nounwind uwtable
declare noundef range(i32 0, 10) i32 @rust_eh_personality(i32 noundef, i32 noundef, i64 noundef, ptr noundef, ptr noundef) unnamed_addr #1

; Function Attrs: mustprogress nocallback nofree nosync nounwind willreturn memory(argmem: readwrite)
declare void @llvm.lifetime.start.p0(ptr captures(none)) #5

; Function Attrs: mustprogress nocallback nofree nosync nounwind willreturn memory(argmem: readwrite)
declare void @llvm.lifetime.end.p0(ptr captures(none)) #5

; Function Attrs: mustprogress nocallback nofree nosync nounwind willreturn memory(inaccessiblemem: write)
declare void @llvm.assume(i1 noundef) #6

; std::rt::lang_start_internal
; Function Attrs: uwtable
declare noundef i64 @_RNvNtCsa9BKTri5B3M_3std2rt19lang_start_internal(ptr noundef nonnull, ptr noalias noundef readonly align 8 captures(address, read_provenance) dereferenceable(48), i64 noundef, ptr noundef, i8 noundef) unnamed_addr #0

; alloc::raw_vec::handle_error
; Function Attrs: cold minsize noreturn optsize uwtable
declare void @_RNvNtCslJsSqIQKwiA_5alloc7raw_vec12handle_error(i64 noundef range(i64 0, -9223372036854775807), i64) unnamed_addr #7

; <std::env::Args as core::iter::traits::iterator::Iterator>::next
; Function Attrs: uwtable
declare void @_RNvXsa_NtCsa9BKTri5B3M_3std3envNtB5_4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4next(ptr dead_on_unwind noalias noundef writable sret([24 x i8]) align 8 captures(none) dereferenceable(24), ptr noalias noundef align 8 dereferenceable(32)) unnamed_addr #0

; Function Attrs: nounwind uwtable
declare noundef i64 @tiny(i64 noundef, i64 noundef) unnamed_addr #1

; std::env::args
; Function Attrs: uwtable
declare void @_RNvNtCsa9BKTri5B3M_3std3env4args(ptr dead_on_unwind noalias noundef writable sret([32 x i8]) align 8 captures(none) dereferenceable(32)) unnamed_addr #0

; <u64 as core::fmt::Display>::fmt
; Function Attrs: uwtable
declare noundef zeroext i1 @_RNvXsd_NtNtNtCsgtPOCBgevO_4core3fmt3num3impyNtB9_7Display3fmt(ptr noalias noundef readonly align 8 captures(address, read_provenance) dereferenceable(8), ptr noalias noundef align 8 dereferenceable(24)) unnamed_addr #0

; std::io::stdio::_print
; Function Attrs: uwtable
declare void @_RNvNtNtCsa9BKTri5B3M_3std2io5stdio6__print(ptr noundef nonnull, ptr noundef nonnull) unnamed_addr #0

; __rustc::__rust_dealloc
; Function Attrs: nounwind allockind("free") uwtable
declare void @_RNvCs9wFQrvczXsK_7___rustc14___rust_dealloc(ptr allocptr noundef nonnull captures(address), i64 noundef, i64 noundef range(i64 1, -9223372036854775807)) unnamed_addr #8

; __rustc::__rust_no_alloc_shim_is_unstable_v2
; Function Attrs: nounwind uwtable
declare void @_RNvCs9wFQrvczXsK_7___rustc35___rust_no_alloc_shim_is_unstable_v2() unnamed_addr #1

; __rustc::__rust_alloc
; Function Attrs: nounwind allockind("alloc,uninitialized,aligned") allocsize(0) uwtable
declare noalias noundef ptr @_RNvCs9wFQrvczXsK_7___rustc12___rust_alloc(i64 noundef, i64 allocalign noundef range(i64 1, -9223372036854775807)) unnamed_addr #9

define noundef i32 @main(i32 %0, ptr %1) unnamed_addr #10 {
top:
  %_7.i = alloca [8 x i8], align 8
  %2 = sext i32 %0 to i64
  call void @llvm.lifetime.start.p0(ptr nonnull %_7.i)
  store ptr @_RNvCshXqY3UYjyfD_4main4main, ptr %_7.i, align 8
; call std::rt::lang_start_internal
  %_0.i = call noundef i64 @_RNvNtCsa9BKTri5B3M_3std2rt19lang_start_internal(ptr noundef nonnull %_7.i, ptr noalias noundef readonly align 8 captures(address, read_provenance) dereferenceable(48) @vtable.0, i64 noundef %2, ptr noundef %1, i8 noundef 0)
  call void @llvm.lifetime.end.p0(ptr nonnull %_7.i)
  %3 = trunc i64 %_0.i to i32
  ret i32 %3
}

; Function Attrs: nocallback nofree nosync nounwind willreturn memory(inaccessiblemem: readwrite)
declare void @llvm.experimental.noalias.scope.decl(metadata) #11

attributes #0 = { uwtable "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #1 = { nounwind uwtable "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #2 = { noinline uwtable "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #3 = { inlinehint uwtable "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #4 = { noinline nounwind uwtable "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #5 = { mustprogress nocallback nofree nosync nounwind willreturn memory(argmem: readwrite) }
attributes #6 = { mustprogress nocallback nofree nosync nounwind willreturn memory(inaccessiblemem: write) }
attributes #7 = { cold minsize noreturn optsize uwtable "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #8 = { nounwind allockind("free") uwtable "alloc-family"="__rust_alloc" "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #9 = { nounwind allockind("alloc,uninitialized,aligned") allocsize(0) uwtable "alloc-family"="__rust_alloc" "alloc-variant-zeroed"="_RNvCs9wFQrvczXsK_7___rustc19___rust_alloc_zeroed" "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #10 = { "frame-pointer"="non-leaf" "probe-stack"="inline-asm" "target-cpu"="apple-m1" }
attributes #11 = { nocallback nofree nosync nounwind willreturn memory(inaccessiblemem: readwrite) }
attributes #12 = { nounwind }
attributes #13 = { cold }
attributes #14 = { noreturn }

!llvm.module.flags = !{!0, !1}
!llvm.ident = !{!2}

!0 = !{i32 8, !"PIC Level", i32 2}
!1 = !{i32 7, !"PIE Level", i32 2}
!2 = !{!"rustc version 1.97.1 (8bab26f4f 2026-07-14)"}
!3 = !{!4}
!4 = distinct !{!4, !5, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main: %_1"}
!5 = distinct !{!5, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main"}
!6 = !{!7}
!7 = distinct !{!7, !8, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtNtCsa9BKTri5B3M_3std3sys4args6common4ArgsECshXqY3UYjyfD_4main: %_1"}
!8 = distinct !{!8, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtNtCsa9BKTri5B3M_3std3sys4args6common4ArgsECshXqY3UYjyfD_4main"}
!9 = !{!10}
!10 = distinct !{!10, !11, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtNtCslJsSqIQKwiA_5alloc3vec9into_iter8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringEECshXqY3UYjyfD_4main: %_1"}
!11 = distinct !{!11, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtNtCslJsSqIQKwiA_5alloc3vec9into_iter8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringEECshXqY3UYjyfD_4main"}
!12 = !{!13}
!13 = distinct !{!13, !14, !"_RNvXse_NtNtCslJsSqIQKwiA_5alloc3vec9into_iterINtB5_8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringENtNtNtCsgtPOCBgevO_4core3ops4drop4Drop4dropCshXqY3UYjyfD_4main: %self"}
!14 = distinct !{!14, !"_RNvXse_NtNtCslJsSqIQKwiA_5alloc3vec9into_iterINtB5_8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringENtNtNtCsgtPOCBgevO_4core3ops4drop4Drop4dropCshXqY3UYjyfD_4main"}
!15 = !{!13, !10, !7, !4}
!16 = !{}
!17 = !{!18}
!18 = distinct !{!18, !19, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueSNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main: %_1.0"}
!19 = distinct !{!19, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueSNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main"}
!20 = !{!18, !13, !10, !7, !4}
!21 = !{i64 14065532566370404}
!22 = !{!23}
!23 = distinct !{!23, !24, !"_RNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0CshXqY3UYjyfD_4main: %_1"}
!24 = distinct !{!24, !"_RNCINvNtCsa9BKTri5B3M_3std2rt10lang_startuE0CshXqY3UYjyfD_4main"}
!25 = !{!26}
!26 = distinct !{!26, !27, !"_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main: %self"}
!27 = distinct !{!27, !"_RINvYNtNtCsa9BKTri5B3M_3std3env4ArgsNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator4foldjNCNvYB3_By_5count0ECshXqY3UYjyfD_4main"}
!28 = !{i64 -1, i64 -9223372036854775808}
!29 = !{!30}
!30 = distinct !{!30, !31, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env4ArgsECshXqY3UYjyfD_4main: %_1"}
!31 = distinct !{!31, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env4ArgsECshXqY3UYjyfD_4main"}
!32 = !{!33}
!33 = distinct !{!33, !34, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main: %_1"}
!34 = distinct !{!34, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtCsa9BKTri5B3M_3std3env6ArgsOsECshXqY3UYjyfD_4main"}
!35 = !{!36}
!36 = distinct !{!36, !37, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtNtCsa9BKTri5B3M_3std3sys4args6common4ArgsECshXqY3UYjyfD_4main: %_1"}
!37 = distinct !{!37, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueNtNtNtNtCsa9BKTri5B3M_3std3sys4args6common4ArgsECshXqY3UYjyfD_4main"}
!38 = !{!39}
!39 = distinct !{!39, !40, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtNtCslJsSqIQKwiA_5alloc3vec9into_iter8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringEECshXqY3UYjyfD_4main: %_1"}
!40 = distinct !{!40, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueINtNtNtCslJsSqIQKwiA_5alloc3vec9into_iter8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringEECshXqY3UYjyfD_4main"}
!41 = !{!42}
!42 = distinct !{!42, !43, !"_RNvXse_NtNtCslJsSqIQKwiA_5alloc3vec9into_iterINtB5_8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringENtNtNtCsgtPOCBgevO_4core3ops4drop4Drop4dropCshXqY3UYjyfD_4main: %self"}
!43 = distinct !{!43, !"_RNvXse_NtNtCslJsSqIQKwiA_5alloc3vec9into_iterINtB5_8IntoIterNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringENtNtNtCsgtPOCBgevO_4core3ops4drop4Drop4dropCshXqY3UYjyfD_4main"}
!44 = !{!42, !39, !36, !33, !30, !26}
!45 = !{!46}
!46 = distinct !{!46, !47, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueSNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main: %_1.0"}
!47 = distinct !{!47, !"_RINvNtCsgtPOCBgevO_4core3ptr9drop_glueSNtNtNtCsa9BKTri5B3M_3std3ffi6os_str8OsStringECshXqY3UYjyfD_4main"}
!48 = !{!42, !39, !36, !33, !30}
!49 = !{!46, !42, !39, !36, !33, !30}
!50 = !{!"branch_weights", i32 2000, i32 2002}
!51 = !{!52, !54}
!52 = distinct !{!52, !53, !"_RNvMs4_NtCslJsSqIQKwiA_5alloc7raw_vecNtB5_11RawVecInner15try_allocate_inCshXqY3UYjyfD_4main: %_0"}
!53 = distinct !{!53, !"_RNvMs4_NtCslJsSqIQKwiA_5alloc7raw_vecNtB5_11RawVecInner15try_allocate_inCshXqY3UYjyfD_4main"}
!54 = distinct !{!54, !55, !"_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main: %_0"}
!55 = distinct !{!55, !"_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec21spec_from_iter_nestedINtB6_3VecyEINtB4_18SpecFromIterNestedyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE9from_iterCshXqY3UYjyfD_4main"}
!56 = !{!54}
!57 = !{!58, !60, !62, !64, !66, !68, !54}
!58 = distinct !{!58, !59, !"_RNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB8_3VecyE14extend_trustedINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE0CshXqY3UYjyfD_4main: %_1"}
!59 = distinct !{!59, !"_RNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB8_3VecyE14extend_trustedINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE0CshXqY3UYjyfD_4main"}
!60 = distinct !{!60, !61, !"_RNCINvNvNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator8for_each4callyNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB1o_3VecyE14extend_trustedINtNtNtBe_3ops5range5RangeyEE0E0CshXqY3UYjyfD_4main: %_1"}
!61 = distinct !{!61, !"_RNCINvNvNtNtNtNtCsgtPOCBgevO_4core4iter6traits8iterator8Iterator8for_each4callyNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB1o_3VecyE14extend_trustedINtNtNtBe_3ops5range5RangeyEE0E0CshXqY3UYjyfD_4main"}
!62 = distinct !{!62, !63, !"_RINvYINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyENtNtNtNtBa_4iter6traits8iterator8Iterator4folduNCINvNvBK_8for_each4callyNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB23_3VecyE14extend_trustedB3_E0E0ECshXqY3UYjyfD_4main: %f"}
!63 = distinct !{!63, !"_RINvYINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyENtNtNtNtBa_4iter6traits8iterator8Iterator4folduNCINvNvBK_8for_each4callyNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB23_3VecyE14extend_trustedB3_E0E0ECshXqY3UYjyfD_4main"}
!64 = distinct !{!64, !65, !"_RINvYINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyENtNtNtNtBa_4iter6traits8iterator8Iterator8for_eachNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB1H_3VecyE14extend_trustedB3_E0ECshXqY3UYjyfD_4main: %f"}
!65 = distinct !{!65, !"_RINvYINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyENtNtNtNtBa_4iter6traits8iterator8Iterator8for_eachNCINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB1H_3VecyE14extend_trustedB3_E0ECshXqY3UYjyfD_4main"}
!66 = distinct !{!66, !67, !"_RINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB6_3VecyE14extend_trustedINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEECshXqY3UYjyfD_4main: %self"}
!67 = distinct !{!67, !"_RINvMsj_NtCslJsSqIQKwiA_5alloc3vecINtB6_3VecyE14extend_trustedINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEECshXqY3UYjyfD_4main"}
!68 = distinct !{!68, !69, !"_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec11spec_extendINtB6_3VecyEINtB4_10SpecExtendyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE11spec_extendCshXqY3UYjyfD_4main: %self"}
!69 = distinct !{!69, !"_RNvXs_NtNtCslJsSqIQKwiA_5alloc3vec11spec_extendINtB6_3VecyEINtB4_10SpecExtendyINtNtNtCsgtPOCBgevO_4core3ops5range5RangeyEE11spec_extendCshXqY3UYjyfD_4main"}
