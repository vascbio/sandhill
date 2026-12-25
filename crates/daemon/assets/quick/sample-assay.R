# Normalised, independent samples only. The Guide's reference comes first.
assay_pilot <- function(a) {
  if(!isTRUE(a$unit %in% c("animal","patient","experiment")) || !identical(a$confirm,"samples"))
    stop("Confirm independent samples. Wells and lanes are technical repeats.")
  if(identical(a$mode,"fixed")) stop("Fixed point shares a reference within each blot. Its one-sample test is not supported.")
  if(!isTRUE(a$mode %in% c("automatic","paired","blocked")) || !isTRUE(a$across %in% c("holm","none")))
    stop("Choose the same test and target adjustment as Compare groups.")
  if(!isTRUE(a$spread %in% c("estimate","upper"))) stop("Choose a pilot SD or its upper limit.")
  if(!length(a$pilot) || !nzchar(trimws(a$pilot))) stop("Choose a finished analysis or paste a sample table.")
  tab <- tryCatch(read.delim(text=a$pilot,quote="",comment.char="",check.names=FALSE,
    colClasses="character",na.strings=character(),fill=FALSE,strip.white=TRUE),
    error=function(e) stop("Paste a tab-separated sample table with a header."))
  scales <- intersect(names(tab),c("relative_log2","relative"))
  if(any(!names(tab) %in% c("sample","target","group","block","relative_log2","relative")) || anyDuplicated(names(tab)) || !all(c("group","target","sample") %in% names(tab)) ||
     length(scales)!=1 || any(c("lane","well","cq","Cq","SEM","SD") %in% names(tab)))
    stop("Use one normalised value per sample and target. Include sample, group, target and relative_log2 or relative. Raw Cq, wells, lanes and summary values cannot be used.")
  if(!"block" %in% names(tab)) tab$block <- ""
  for(id in c("sample","group","target","block")) tab[[id]] <- trimws(tab[[id]])
  if(!nrow(tab) || any(!nzchar(tab$sample) | !nzchar(tab$target) | !nzchar(tab$group)))
    stop("Every row needs an independent sample ID, group and target.")
  if(anyDuplicated(tab[c("sample","target")])) stop("Repeated sample and target. Combine technical wells or lanes in the original Guide first.")
  if(anyDuplicated(unique(tab[c("sample","group")])$sample)) stop("A sample occurs in two groups. Give distinct samples unique IDs and use block for pairing.")
  raw <- trimws(tab[[scales]])
  x <- suppressWarnings(as.numeric(raw))
  if(any(!is.finite(x) & !raw %in% c("","NA"))) stop("Use numeric sample values. Leave missing results blank.")
  if(scales=="relative") {
    if(any(x<=0,na.rm=TRUE)) stop("Linear relative values must be positive before taking log2.")
    x <- log2(x)
  }
  tab$value <- x
  targets <- unique(tab$target)
  groups <- unique(tab$group)
  order <- as.character(unlist(a$levels))
  groups <- unique(c(order[order %in% groups],groups))
  k <- length(groups)
  if(!k %in% 2:6 || length(targets)>8) stop("Use two to six groups and up to eight targets.")
  paired <- a$mode=="paired"
  blocked <- a$mode=="blocked"
  blot <- a$design=="blot"
  if(paired && k!=2) stop("Pairing needs exactly two groups and one partner per sample.")
  if(blocked && !blot && k==2) stop("Two-group RT-qPCR does not run a block ANOVA. Choose automatic Welch or confirm one-to-one pairing.")
  if(paired && !isTRUE(a$pair_unit %in% c("same","different"))) stop("Say whether each pair comes from one unit or two.")
  pilot <- lapply(targets,function(t) {
    v <- tab[tab$target==t & is.finite(tab$value),]
    counts <- table(factor(v$group,levels=groups))
    if(any(counts<2)) stop(sprintf("%s needs at least two independent values in every group. Missing values are not zeros.",t))
    if(paired || blocked) {
      if(any(!nzchar(v$block))) stop("Give a block ID for each sample.")
      layout <- table(v$block,v$group)
      if(any(layout==0)) stop("Every pair, experiment or membrane must contain every group. Rearrange the samples first.")
      if((paired || !blot) && any(layout!=1)) stop("Use exactly one sample per group in each pair or RT-qPCR experiment.")
      if(nrow(layout)<2) stop("At least two independent blocks are needed to plan this design.")
    }
    if(paired) {
      w <- with(v,tapply(value,list(block,factor(group,levels=groups)),mean))
      return(c(sd=sd(w[,2]-w[,1]),df=nrow(w)-1,least=nrow(w)))
    }
    fit <- if(blocked) lm(value~factor(block)+factor(group),data=v) else lm(value~factor(group),data=v)
    c(sd=sigma(fit),df=df.residual(fit),least=if(blocked) nrow(layout) else min(counts))
  })
  info <- do.call(rbind,pilot)
  if(any(!is.finite(info)) || any(info[,"sd"]<sqrt(.Machine$double.eps)))
    stop("The pilot has no measurable residual spread. Use a larger independent pilot.")
  low <- info[,"sd"]*sqrt(info[,"df"]/qchisq(.95,info[,"df"]))
  high <- info[,"sd"]*sqrt(info[,"df"]/qchisq(.05,info[,"df"]))
  counts <- vapply(targets,function(t) {
    v <- tab[tab$target==t,]
    paste(as.integer(table(factor(v$group[is.finite(v$value)],levels=groups))),collapse="/")
  },"")
  text <- paste(sprintf("%s: %s samples, log2 SD %.3g (%.3g–%.3g).",targets,counts,info[,"sd"],low,high),collapse=" ")
  missing <- sum(!is.finite(x))
  if(missing) text <- paste(text,sprintf("%d missing values excluded, never replaced by zero.",missing))
  pairs <- if(isTRUE(nzchar(trimws(a$pairs)))) {
    if(!grepl("^[0-9]+-[0-9]+(,[0-9]+-[0-9]+)*$",gsub(" ","",a$pairs,fixed=TRUE))) stop("Use group numbers for pairs, e.g. 1-2, 2-3.")
    matrix(as.numeric(strsplit(a$pairs,"[,-]")[[1]]),ncol=2,byrow=TRUE)
  } else cbind(1,2:k)
  if(any(!pairs %in% seq_len(k)) || any(pairs[,1]==pairs[,2]) || anyDuplicated(apply(pairs,1,function(p) paste(sort(p),collapse="-"))))
    stop("Check the comparison pairs. Each needs two different groups and may appear once.")
  method <- if(paired) "Paired" else if(!blocked && k==2) "Welch" else
    if(isTRUE(nzchar(trimws(a$pairs)))) "Tukey" else "Dunnett"
  folds <- suppressWarnings(as.numeric(strsplit(paste0(a$fold,",."),",",fixed=TRUE)[[1]]))
  folds <- head(folds,-1)
  if(length(folds)!=(k-1)*length(targets) || any(!is.finite(folds) | folds<=0))
    stop(sprintf("Enter %d positive folds in target order, each relative to group 1.",(k-1)*length(targets)))
  mu <- rbind(0,matrix(log2(folds),k-1))
  d <- mu[pairs[,2],,drop=FALSE]-mu[pairs[,1],,drop=FALSE]
  if(any(d==0)) stop("A planned comparison has no change. Choose a meaningful fold different from 1.")
  names <- unlist(lapply(targets,function(t) paste(t,groups[pairs[,2]],"vs",groups[pairs[,1]])))
  capacity <- if(blocked && blot) size_number(a$capacity,"independent samples per group per membrane",51) else 1
  if(capacity!=floor(capacity)) stop("Use a whole number of independent samples per group per membrane.")
  if(capacity>1 && a$unit=="experiment") stop("An independent experiment contributes one sample per group. Repeated lanes do not count.")
  adjusted <- a$across=="holm" && length(d)>1
  if(adjusted && length(d)>12) stop("Holm simulation supports up to 12 comparison rows. Keep the full family together.")
  rho <- if(adjusted && length(targets)>1) size_number(a$rho,"the common target correlation",1,TRUE) else 0
  K <- diag(k)[pairs[,2],,drop=FALSE]-diag(k)[pairs[,1],,drop=FALSE]
  list(text=text,groups=groups,targets=targets,labels=names,small=any(info[,"least"]<10),
       scale=scales,sd=if(a$spread=="upper") high else info[,"sd"],
       d=d,K=K,method=method,blocked=blocked,capacity=capacity,adjusted=adjusted,rho=rho)
}

# Each target has one model. Correlate the targets of each independent
# sample, then step down across all reported comparisons as qpcr.R does.
assay_core <- function(d,K,sd,method,blocked,capacity,adjusted,rho,target,alpha,fixed,loss,dq) plan_seed({
  k <- ncol(K)
  m <- nrow(K)
  genes <- ncol(d)
  rows <- length(d)
  paired <- method=="Paired"
  welch <- method=="Welch"
  if(fixed%%capacity || fixed/capacity<2) stop("Available samples must fill at least two whole blocks at the planned capacity.")
  if((welch || paired) && rows==1) {
    z <- sandhill_size_core(abs(d[1]),sd[1],paired,alpha,target,fixed)
    z$reverse <- sign(d[1])*z$mde
    z$each <- z$power
    z$available <- z$fixed_power
    return(z)
  }
  B <- 20000L
  corr <- diag(genes)*(1-rho)+rho
  normal <- function(n) matrix(rnorm(n*genes),n)%*%chol(corr)
  squares <- function(df) {
    if(genes==1) return(matrix(rchisq(B,df),B))
    if(df>=genes) {
      w <- rWishart(B,df,corr)
      return(matrix(w[cbind(rep(seq_len(genes),B),rep(seq_len(genes),B),rep(seq_len(B),each=genes))],B,byrow=TRUE))
    }
    Reduce("+",lapply(seq_len(df),function(i) normal(B)^2))
  }
  draws <- function(n) {
    set.seed(1831L+n)
    df <- if(paired || welch) n-1 else k*(n-1)-if(blocked) n/capacity-1 else 0
    errors <- if(paired) normal(B) else {
      e <- normal(B*k)
      do.call(cbind,lapply(seq_len(genes),function(j) matrix(e[,j],B)%*%t(K)/sqrt(2)))
    }
    variance <- squares(df)/df
    if(welch) {
      other <- squares(df)/df
      df <- df*(variance+other)^2/(variance^2+other^2)
      variance <- (variance+other)/2
    }
    cuts <- if(!welch && !paired) vapply(alpha/seq(rows,1),function(p)
      if(method=="Tukey") qtukey(1-p,k,df)/sqrt(2) else if(m==1) qt(1-p/2,df) else
        dq(rep(sqrt(.5),m),df,level=1-p),0) else NULL
    list(e=errors,v=sqrt(variance[,rep(seq_len(genes),each=m),drop=FALSE]),df=df,cuts=cuts)
  }
  cache <- new.env(parent=emptyenv())
  evaluate <- function(n,scale=1) {
    key <- as.character(n)
    if(scale==1 && !is.null(cache[[key]])) return(cache[[key]])
    shift <- as.vector(sweep(d,2,sd,"/"))*scale*sqrt(n/if(paired) 1 else 2)
    if(!adjusted && (paired || welch)) {
      p <- vapply(seq_len(genes),function(j) sandhill_size_core(abs(d[j])*scale,sd[j],paired,alpha,target,n,only_power=TRUE),0)
    } else if(!adjusted) {
      df <- k*(n-1)-if(blocked) n/capacity-1 else 0
      cut <- if(method=="Tukey") qtukey(1-alpha,k,df)/sqrt(2) else if(m==1) qt(1-alpha/2,df) else dq(rep(sqrt(.5),m),df,level=1-alpha)
      p <- pt(-cut,df,shift)+pt(cut,df,shift,lower.tail=FALSE)
    } else {
      z <- if(n==fixed) fixed_draw else draws(n)
      t <- abs(sweep(z$e,2,shift,"+"))/z$v
      if(is.null(z$cuts)) t <- 2*pt(-t,z$df)
      # At threshold alpha/(rows-j+1), at least j rows must pass
      # and all preceding Holm steps must have succeeded.
      hit <- matrix(FALSE,B,rows)
      eligible <- rep(TRUE,B)
      for(j in seq_len(rows)) {
        pass <- if(is.null(z$cuts)) t<=alpha/(rows-j+1) else t>=z$cuts[j]
        eligible <- eligible & rowSums(pass)>=j
        hit <- hit | (pass & eligible)
      }
      p <- colMeans(hit)
    }
    out <- list(n=n,p=min(p),each=p)
    if(scale==1) cache[[key]] <- out
    out
  }
  if(adjusted) fixed_draw <- draws(fixed)
  lo <- 1
  hi <- 2
  while(evaluate(hi*capacity)$p<target) {
    if(hi*capacity>=2000) stop("Over 2,000 per group. Check the fold and the pilot spread.")
    lo <- hi
    hi <- min(floor(2000/capacity),2*hi)
    if(hi==lo) stop("The next whole block exceeds 2,000 per group.")
  }
  while(hi-lo>1) {
    mid <- floor((hi+lo)/2)
    if(evaluate(mid*capacity)$p>=target) hi <- mid else lo <- mid
  }
  n <- hi*capacity
  z <- evaluate(n)
  left <- 0
  right <- 1
  while(evaluate(fixed,right)$p<target) {
    right <- right*2
    if(right>1e6) stop("No finite fold threshold in this direction.")
  }
  for(i in 1:25) {
    mid <- (left+right)/2
    if(evaluate(fixed,mid)$p>=target) right <- mid else left <- mid
  }
  grid <- unique(sort(c(pmax(2,round(seq(2,max(hi,fixed/capacity),length.out=10)))*capacity,n,fixed)))
  list(n=n,power=z$p,each=z$each,available=evaluate(fixed)$each,fixed_power=evaluate(fixed)$p,
       reverse=as.vector(d)*right,curve=lapply(grid,function(i) list(n=i,p=evaluate(i)$p)))
})

assay_code <- function(args,multiplier) {
  env <- environment(sandhill_stats$dunnett_q)
  definitions <- function(keys,where) paste(vapply(keys,function(key)
    paste(key,"<-",paste(deparse(get(key,where)),collapse="\n")),""),collapse="\n")
  deps <- if(args$method=="Dunnett") definitions(c("hermite","dunnett_inside","dunnett_q"),env) else "dunnett_q <- NULL"
  paste0("local({\ncache <- list()\n",deps,"\n",
    definitions(c("plan_seed","sandhill_size_core","assay_core"),environment(assay_code)),
    "\nz <- do.call(assay_core,c(",paste(capture.output(dput(args)),collapse="\n"),",list(dq=dunnett_q)))",
    "\nz$prepare <- ceiling(signif(z$n/(1-",args$loss,"),14))\nz$total <- z$prepare*",multiplier,"\nz\n})")
}

size_assay <- function(a) {
  if(!identical(a$purpose,"next")) stop("Plan a new study. Do not estimate power from the observed fold.")
  if(!length(a$source) || !nzchar(trimws(a$source))) stop("Give the pilot source.")
  p <- assay_pilot(a)
  alpha <- size_number(a$alpha,"alpha",50)/100
  target <- size_number(a$power,"power",100)/100
  loss <- size_number(a$loss,"expected loss",100,TRUE)/100
  fixed <- size_number(a$fixed,"available samples",100001)
  if(alpha<.0001 || target<=.5 || fixed<2 || fixed!=floor(fixed)) stop("Use whole counts of at least two, alpha of at least 0.01% and power above 50%.")
  args <- c(p[c("d","K","sd","method","blocked","capacity","adjusted","rho")],
            list(target=target,alpha=alpha,fixed=fixed,loss=loss))
  z <- do.call(assay_core,c(args,list(dq=sandhill_stats$dunnett_q)))
  unit <- switch(a$unit,animal="animals",patient="patients",experiment="independent experiments")
  blot <- a$design=="blot"
  paired <- p$method=="Paired"
  k <- length(p$groups)
  z$prepare <- size_prepare(z$n,loss)
  if(!is.finite(z$prepare) || z$prepare>1e7) stop("Check the expected loss.")
  multiplier <- if((paired && a$pair_unit=="same") || (p$blocked && a$unit=="experiment")) 1 else k
  z$total <- z$prepare*multiplier
  z$groups <- p$groups
  z$assay <- TRUE
  z$small <- p$small
  z$unit <- unit
  z$test <- paste(if(blot) "Western blot" else "RT-qPCR","·",
    if(paired) "paired t-test" else if(p$method=="Welch") "Welch’s t-test" else
    paste(if(p$blocked) "blocked ANOVA" else "ANOVA","with",p$method),
    if(p$adjusted) "· Holm across every comparison row" else if(length(p$d)>1) "· no adjustment across targets" else "")
  z$summary <- paste(paste(p$groups,collapse=" / "),p$text,
    if(paired) "SD of paired differences." else if(p$blocked) "Residual SD after fitting blocks and groups." else "Pooled within-group SD.",
    if(p$small) "Small pilot. The SD is uncertain." else "",
    "Ranges are 90% normal-theory intervals.",if(a$spread=="upper") "Using the upper limits." else "Using the estimates.")
  if(!is.null(a$notes)) z$summary <- paste(z$summary,a$notes)
  z$allocation <- if(paired) sprintf("Analyse %d complete pairs. Prepare %d pairs (%d %s).",z$n,z$prepare,z$total,unit) else
    sprintf("Analyse %d per group. Prepare %d per group (%d %s).",z$n,z$prepare,z$total,unit)
  if(p$blocked) z$allocation <- paste(z$allocation,sprintf("For analysis: %d complete %s, %d samples from each group per block.",
    z$n/p$capacity,if(blot && !identical(a$block_kind,"experiment")) "membranes" else "experiments",p$capacity))
  if(any(!is.finite(2^z$reverse) | 2^z$reverse==0)) stop("The detectable fold is outside the numeric range.")
  describe <- function(x) format(signif(2^x,4),trim=TRUE)
  z$assumptions <- paste(sprintf("%s: %s×, %.2f%% power.",p$labels,describe(as.vector(p$d)),100*z$each),collapse=" ")
  z$reverse <- paste(sprintf("With %d %s: ",fixed,if(paired)"complete pairs" else "evaluable per group"),
    paste(sprintf("%s %.2f%%, detectable at %s×.",p$labels,100*z$available,describe(z$reverse)),collapse=" "),
    if(length(p$d)>1) "All planned log2 differences scaled together." else "")
  if(p$adjusted) {
    ci <- plan_interval(z$power*20000,20000)
    z$evidence <- sprintf("Weakest comparison: %d/20,000. Wilson 95%% interval %.2f–%.2f%%. SE %.2f points.%s",
      round(z$power*20000),ci[1]*100,ci[2]*100,sqrt(z$power*(1-z$power)/20000)*100,
      if(ci[1]<=target) " Borderline. The minimum is uncertain." else "")
  }
  z$methods <- paste(z$test,sprintf("on normalised log2 values (two-sided alpha %g, %.1f%% target for each contrast).",alpha,100*target),
    sprintf("Pilot: %s. %s",a$source,z$summary),z$assumptions,z$allocation,
    sprintf("%.2f%% expected %s loss. Power assumes the stated complete allocation.",100*loss,if(paired)"pair" else "sample"),
    if(p$adjusted) paste(z$evidence,"L'Ecuyer-CMRG, seed 1831 plus count.",
      if(length(p$targets)>1) sprintf("Common residual correlation across targets %.3g. All targets measured on the same samples.",p$rho) else ""),
    "ARRIVE 2.0 item 2, NC3Rs EDA.")
  z$code <- assay_code(args,multiplier)
  list(sentence=sprintf("Prepare %d %s.",z$total,unit),facts=z)
}

# A batch can reference a snapshot of a sample plan. Always recalculate
# from its assumptions, using the batch's alpha, target and loss once.
assay_batch <- function(a) {
  if(!identical(a$unit,"animal") || !identical(a$purpose,"next")) stop("Use independent animals in a new batch.")
  if(!identical(a$goal,"each")) stop("Joint power across different assays needs a validated joint model. Choose individual goals.")
  count <- size_number(a$count,"number of measurements",5)
  if(count<2 || count!=floor(count)) stop("Choose two to four measurements.")
  shared <- size_number(a$loss,"shared loss",100,TRUE)/100
  group_order <- NULL
  batch <- character(count)
  lines <- codes <- character(count)
  need <- prep <- numeric(count)
  for(i in seq_len(count)) {
    field <- function(key) a[[paste0(key,i)]]
    day <- size_number(field("day"),"the collection day",3651,TRUE)
    if(day!=floor(day) || !isTRUE(field("use") %in% c("share","separate")))
      stop("Give a whole collection day and confirm which tissues can be shared.")
    batch[i] <- if(field("use")=="share") paste0("day",day) else paste0("own",i)
    fail <- size_number(field("fail"),"assay loss",100,TRUE)/100
    row <- field("attached")
    if(is.list(row)) {
      if(!isTRUE(row$design %in% c("blot","qpcr")) || !identical(row$unit,"animal") || identical(row$mode,"paired"))
        stop("A shared batch needs independent animals in two groups. Patient, experiment and paired plans cannot join it.")
      row$power <- a$power
      row$alpha <- a$alpha
      row$fixed <- a$fixed
      row$loss <- "0"
      z <- size_assay(row)$facts
      if(length(z$groups)!=2 || (!is.null(group_order) && !identical(group_order,z$groups)))
        stop("Use the same two groups in the same order for all assays.")
      group_order <- z$groups
      need[i] <- z$n
      codes[i] <- paste0("(",z$code,")$n")
      detail <- paste(z$test,z$summary,z$assumptions,z$allocation,paste("Source:",row$source))
    } else {
      if(!length(field("name")) || !nzchar(trimws(field("name")))) stop("Name the measurement.")
      delta <- abs(suppressWarnings(as.numeric(field("diff"))))
      common <- list(d=size_number(delta,"difference"),s=size_number(field("spread"),"SD"),paired=FALSE,
        alpha=size_number(a$alpha,"alpha",50)/100,target=size_number(a$power,"power",100)/100,
        fixed=size_number(a$fixed,"available count",100001))
      if(common$target<=.5 || common$fixed<2 || common$fixed!=floor(common$fixed)) stop("Check power and available count.")
      z <- do.call(sandhill_size_core,common)
      need[i] <- z$n
      codes[i] <- paste0("do.call(sandhill_size_core,",paste(capture.output(dput(common)),collapse="\n"),")$n")
      detail <- sprintf("%s, Welch, difference %g, SD %g.",field("name"),delta,common$s)
    }
    prep[i] <- ceiling(signif(need[i]/((1-shared)*(1-fail)),14))
    lines[i] <- sprintf("Day %d. %s Need %d evaluable, prepare %d per group (%.2f%% extra loss).",
                       day,detail,need[i],prep[i],100*fail)
  }
  if(any(!is.finite(prep) | prep>1e7)) stop("Review the planned losses.")
  if(!length(a$source) || !nzchar(trimws(a$source))) stop("Give the source of the batch assumptions.")
  id <- match(batch,unique(batch))
  allocated <- vapply(unique(batch),function(b) max(prep[batch==b]),0)
  n <- sum(allocated)
  summary <- paste(sprintf("Batch %d. %s",id,lines),collapse=" ")
  allocation <- paste(sprintf("Batch %d: %d per group.",seq_along(allocated),allocated),collapse=" ")
  test <- sprintf("Separate targets · %.2f%% shared loss once · two groups",shared*100)
  note <- "Reserve tissue before splitting into complete assay blocks. No joint power claim."
  methods <- paste(test,allocation,summary,note,sprintf("Target %s%% per comparison, alpha %s%%. Source: %s. Prepare %d animals.",a$power,a$alpha,a$source,n*2))
  dump <- function(x) paste(capture.output(dput(x)),collapse="\n")
  fail <- vapply(seq_len(count),function(i) as.numeric(a[[paste0("fail",i)]])/100,0)
  code <- paste0("local({\nsandhill_size_core <- ",paste(deparse(sandhill_size_core),collapse="\n"),
     "\nneed <- c(",paste(codes,collapse=",\n"),")\nprep <- ceiling(signif(need/((1-",dump(shared),")*(1-",dump(fail),")),14))",
     "\nby_batch <- tapply(prep,",dump(id),",max)\nlist(needed=need, by_batch=by_batch,total=2*sum(by_batch))\n})")
  list(sentence=sprintf("Prepare %d animals.",2*n),facts=list(multi_measure=TRUE,n=max(need),prepare=n,total=2*n,
    allocation=allocation,summary=summary,assumptions=note,test=test,methods=methods,code=code))
}
