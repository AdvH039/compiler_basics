use llvm_sys::core::*;
use llvm_sys::prelude::*;
use llvm_sys::target::{
    LLVM_InitializeAllAsmParsers, LLVM_InitializeAllTargetMCs, LLVM_InitializeAllTargetInfos,
    LLVM_InitializeAllTargets,
};
use llvm_sys::bit_reader::LLVMParseBitcodeInContext2;
use llvm_sys::ir_reader::LLVMParseIRInContext;
use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::ptr;

fn main() {
   unsafe {
        LLVM_InitializeAllTargetInfos();
        LLVM_InitializeAllTargets();
        LLVM_InitializeAllTargetMCs();
        LLVM_InitializeAllAsmParsers();
    }
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("Usage: {} <module.ll or module.bc>", args[0]);
        std::process::exit(1);
    }
    let filename = &args[1];
    let filename_c = CString::new(filename.as_str()).expect("CString conversion failed");
    let context = unsafe { LLVMContextCreate() };
    if context.is_null() {
        eprintln!("Failed to create LLVM context");
        return;
    }
    let mut mem_buf: LLVMMemoryBufferRef = ptr::null_mut();
    let mut file_err: *mut i8 = ptr::null_mut();

    let load_res = unsafe {
        LLVMCreateMemoryBufferWithContentsOfFile(
            filename_c.as_ptr(),
            &mut mem_buf,
            &mut file_err,
        )
    };
    if load_res != 0 {
        // I/O error – report and bail out
        let msg = if !file_err.is_null() {
            unsafe { CStr::from_ptr(file_err).to_string_lossy().into_owned() }
        } else {
            "unknown file error".to_string()
        };
        eprintln!("File I/O error: {}", msg);
        unsafe { LLVMDisposeMessage(file_err) };
        unsafe { LLVMContextDispose(context) };
        return;
    }
    let mut module: LLVMModuleRef = ptr::null_mut(); // will be filled on success
    let bitcode_res = unsafe { LLVMParseBitcodeInContext2(context, mem_buf, &mut module) };
    
    if bitcode_res != 0 {
        // Reset the module pointer – the function will write into it.
        module = ptr::null_mut();

        // Prepare the two out‑parameters exactly like the reference code.
        let mut module_out = MaybeUninit::<LLVMModuleRef>::uninit();
        let mut err_out = MaybeUninit::<*mut i8>::uninit();

        // NOTE: `LLVMParseIRInContext` returns 0 on success.
        let parse_res = unsafe {
            LLVMParseIRInContext(
                context,
                mem_buf,
                module_out.as_mut_ptr(),
                err_out.as_mut_ptr(),
            )
        };

        if parse_res != 0 {
            // Parsing failed – fetch the error string.
            let err_ptr = unsafe { err_out.assume_init() };
            let err_msg = if !err_ptr.is_null() {
                unsafe { CStr::from_ptr(err_ptr).to_string_lossy().into_owned() }
            } else {
                "unknown parse error".to_string()
            };
            eprintln!("IR parse error: {}", err_msg);
            if !err_ptr.is_null() {
                unsafe { LLVMDisposeMessage(err_ptr) };
            }
            // Clean‑up and exit.
            unsafe {
                LLVMDisposeMemoryBuffer(mem_buf);
                LLVMContextDispose(context);
            }
            return;
        }

        // Success – take the module out of the MaybeUninit.
        module = unsafe { module_out.assume_init() };
    }
    
    let instr_cnt = unsafe { count_all_instructions(module) };
    println!("Total instructions: {}", instr_cnt);
    
    unsafe {
        LLVMDisposeMemoryBuffer(mem_buf);
        LLVMDisposeModule(module);
        LLVMContextDispose(context);
    }
}


unsafe fn count_all_instructions(module: LLVMModuleRef) -> usize {
    let mut total = 0usize;

    let mut func = LLVMGetFirstFunction(module);
    while !func.is_null() {
        // Skip pure declarations (no body)
        if LLVMIsDeclaration(func) == 0 {
            let mut bb = LLVMGetFirstBasicBlock(func);
            while !bb.is_null() {
                let mut inst = LLVMGetFirstInstruction(bb);
                while !inst.is_null() {
                    total += 1;
                    inst = LLVMGetNextInstruction(inst);
                }
                bb = LLVMGetNextBasicBlock(bb);
            }
        }
        func = LLVMGetNextFunction(func);
    }

    total
}